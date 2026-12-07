//! Install-time plugin tier index (`plugin-tier-index.json`).
//!
//! Each third-party package of a profile is classified once, when it is
//! installed, enabled or disabled, or first seen at Host boot, and the result
//! is kept in the profile's [`INDEX_FILE`] for the native shell to read before
//! its first frame. Routing is per slot: a slot whose entry code stays within
//! standard components and the composer anchors the native seats provide
//! routes to the native seat (`native-jsc`); a slot whose code reaches raw
//! page DOM, canvas, WebGL, frames or media routes to the shared Web client
//! surface (`webview`). Client code outside any slot that patches the page
//! routes the page to the shared surface as well, and `webserver/index-inject`
//! rows render there through the index overlay.

mod scan;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Profile-relative file holding the index.
pub const INDEX_FILE: &str = "plugin-tier-index.json";

pub const SCHEMA_VERSION: u32 = 1;
/// Revision of the classification rules; a change reclassifies every package.
const CLASSIFIER_REVISION: &[u8] = b"2";
const MAX_SOURCE_BYTES: u64 = 8 << 20;
const MAX_HOST_DEPTH: usize = 4;
const TOKEN_PREFIXES: [&str; 6] = ["--dsh-", "--bg-", "--fg-", "--accent-", "--font-", "--radius-"];

static ROUTE_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\.(?:get|post|put|patch|delete|all|use|route|register)\s*\(\s*['"`](/[A-Za-z0-9_\-]+)"#).expect("valid pattern")
});
static ROOT_BLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":root\s*\{([^}]*)\}").expect("valid pattern"));
static CSS_VAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(--[A-Za-z0-9_\-]+)\s*:\s*([^;}]+)").expect("valid pattern"));
static FONT_FACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"@font-face\s*\{[^}]*font-family\s*:\s*['"]?([^;'"}]+)"#).expect("valid pattern"));
static NEGATIVE_Z: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"z-?[iI]ndex['\x22]?\s*:\s*['\x22]?-\d").expect("valid pattern"));

/// The surface a slot entry or page effect renders on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Route {
    /// A native seat.
    NativeJsc,
    /// The shared Web client surface.
    Webview,
}

/// A browser mechanism that needs the Web client page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Signal {
    /// Queries Web client elements other than the provided composer anchors.
    HostDom,
    /// Mounts elements into the page body.
    BodyMount,
    Canvas,
    /// WebGL or WebGPU.
    Webgl,
    Iframe,
    /// Video or audio elements.
    Media,
}

/// The package's overall tier, the most demanding of its parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// No client contribution.
    Backend,
    Tier1Jsc,
    Tier2Web,
}

/// Where a Tier 2 package's surface sits relative to the native shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layer {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "overlay")]
    Overlay,
    #[serde(rename = "underlay+overlay")]
    UnderlayOverlay,
}

/// Routing of one slot the package injects into or declares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotRoute {
    pub slot: String,
    /// Whether the package declares this slot rather than injecting into it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub declared: bool,
    pub route: Route,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signals: Vec<Signal>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selectors: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tier0Tokens {
    pub css_vars: BTreeMap<String, String>,
    pub fonts: Vec<String>,
}

/// One package's entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginTier {
    pub enabled: bool,
    pub tier: Tier,
    /// Compatibility bucket of the market scan: `A`, `C` or `D`.
    pub bucket: String,
    pub layer: Layer,
    pub client_immediately: bool,
    pub needs_node_at_boot: bool,
    pub slots: Vec<String>,
    pub route_prefixes: Vec<String>,
    pub dom_anchors: Vec<String>,
    pub tier0_tokens: Tier0Tokens,
    /// Seat sizes the native shell last measured, kept across refreshes.
    #[serde(default)]
    pub last_measured_rects: BTreeMap<String, [u32; 2]>,
    /// Per-slot routing behind `tier`.
    #[serde(default)]
    pub slot_routes: Vec<SlotRoute>,
    /// Where client effects outside any slot land; absent when there are none
    /// that need the Web client page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_route: Option<Route>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub page_signals: Vec<Signal>,
    /// Whether the host half pushes `webserver/index-inject` rows.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub index_inject: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default)]
    pub digest: String,
    /// Why the package could not be classified: the last-resort diagnostic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
}

impl PluginTier {
    fn unclassified(enabled: bool, version: Option<String>, failure: String) -> Self {
        Self {
            enabled,
            tier: Tier::Backend,
            bucket: "A".into(),
            layer: Layer::None,
            client_immediately: false,
            needs_node_at_boot: false,
            slots: Vec::new(),
            route_prefixes: Vec::new(),
            dom_anchors: Vec::new(),
            tier0_tokens: Tier0Tokens::default(),
            last_measured_rects: BTreeMap::new(),
            slot_routes: Vec::new(),
            page_route: None,
            page_signals: Vec::new(),
            index_inject: false,
            version,
            digest: String::new(),
            failure: Some(failure),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub has_any_tier2_overlay: bool,
    pub has_any_tier2_underlay: bool,
    pub boot_node_eagerly: bool,
    pub eager_route_prefixes: Vec<String>,
}

impl Summary {
    fn of(plugins: &BTreeMap<String, PluginTier>) -> Self {
        let enabled = || plugins.values().filter(|plugin| plugin.enabled);
        let mut prefixes: Vec<String> = enabled().flat_map(|plugin| plugin.route_prefixes.iter().cloned()).collect();
        prefixes.sort_unstable();
        prefixes.dedup();
        Self {
            has_any_tier2_overlay: enabled().any(|plugin| plugin.layer != Layer::None),
            has_any_tier2_underlay: enabled().any(|plugin| plugin.layer == Layer::UnderlayOverlay),
            boot_node_eagerly: enabled().any(|plugin| plugin.needs_node_at_boot),
            eager_route_prefixes: prefixes,
        }
    }
}

/// The whole index file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierIndex {
    pub schema_version: u32,
    pub generated_at: String,
    pub cordis_lock_hash: String,
    pub plugins: BTreeMap<String, PluginTier>,
    pub summary: Summary,
}

impl TierIndex {
    fn same_content(&self, other: &Self) -> bool {
        self.schema_version == other.schema_version
            && self.cordis_lock_hash == other.cordis_lock_hash
            && self.plugins == other.plugins
            && self.summary == other.summary
    }
}

#[derive(Debug, thiserror::Error)]
pub enum TierIndexError {
    #[error("cannot read {path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot parse {path}: {source}")]
    Parse { path: PathBuf, source: serde_json::Error },
    #[error("cannot write {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
}

/// The profile's stored index, if one of this schema exists.
pub fn read(profile_dir: &Path) -> Result<Option<TierIndex>, TierIndexError> {
    let path = profile_dir.join(INDEX_FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(TierIndexError::Read { path, source }),
    };
    let index: TierIndex = serde_json::from_str(&text).map_err(|source| TierIndexError::Parse { path, source })?;
    Ok((index.schema_version == SCHEMA_VERSION).then_some(index))
}

/// Reclassify every third-party dependency of the profile whose version or
/// client code changed since the stored index, apply `enabled`, drop removed
/// packages, and store the result when it changed.
pub fn refresh(profile_dir: &Path, enabled: &dyn Fn(&str) -> bool) -> Result<TierIndex, TierIndexError> {
    let manifest_path = profile_dir.join("package.json");
    let manifest_bytes = fs::read(&manifest_path).map_err(|source| TierIndexError::Read { path: manifest_path.clone(), source })?;
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).map_err(|source| TierIndexError::Parse { path: manifest_path, source })?;
    let mut lock = Sha256::new();
    lock.update(&manifest_bytes);
    for name in ["pnpm-lock.yaml", "package-lock.json", "cordis.yml", "cordis.patch.yml"] {
        if let Ok(bytes) = fs::read(profile_dir.join(name)) {
            lock.update(&bytes);
        }
    }
    let mut names: Vec<&str> = ["dependencies", "optionalDependencies"]
        .iter()
        .filter_map(|field| manifest.get(field).and_then(Value::as_object))
        .flat_map(|deps| deps.keys().map(String::as_str))
        .filter(|name| !name.starts_with("@deepseek-ai/"))
        .collect();
    names.sort_unstable();
    names.dedup();
    let stored = read(profile_dir).ok().flatten().unwrap_or_default();
    let mut plugins = BTreeMap::new();
    for name in names {
        let dir = profile_dir.join("node_modules").join(name);
        if !dir.join("package.json").is_file() {
            continue;
        }
        let on = enabled(name);
        let mut plugin = match fingerprint(&dir) {
            Ok((version, digest)) => match stored.plugins.get(name) {
                Some(known) if known.digest == digest && known.version == version && known.failure.is_none() => known.clone(),
                _ => classify(&dir, version, digest),
            },
            Err(error) => PluginTier::unclassified(on, None, error.to_string()),
        };
        plugin.enabled = on;
        if let Some(known) = stored.plugins.get(name) {
            plugin.last_measured_rects = known.last_measured_rects.clone();
        }
        plugins.insert(name.to_owned(), plugin);
    }
    let summary = Summary::of(&plugins);
    let index = TierIndex {
        schema_version: SCHEMA_VERSION,
        generated_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        cordis_lock_hash: format!("sha256:{}", hex(&lock.finalize())),
        plugins,
        summary,
    };
    if index.same_content(&stored) {
        return Ok(stored);
    }
    let path = profile_dir.join(INDEX_FILE);
    let staged = profile_dir.join(format!(".{INDEX_FILE}.tmp"));
    let text = serde_json::to_string_pretty(&index).expect("serializable index");
    fs::write(&staged, text)
        .and_then(|()| fs::rename(&staged, &path))
        .map_err(|source| TierIndexError::Write { path, source })?;
    Ok(index)
}

/// Classify the package at `dir`, enabled.
pub fn classify_package(dir: &Path) -> PluginTier {
    match fingerprint(dir) {
        Ok((version, digest)) => classify(dir, version, digest),
        Err(error) => PluginTier::unclassified(true, None, error.to_string()),
    }
}

fn classify(dir: &Path, version: Option<String>, digest: String) -> PluginTier {
    let manifest = match read_json(&dir.join("package.json")) {
        Ok(manifest) => manifest,
        Err(error) => return PluginTier::unclassified(true, version, error.to_string()),
    };
    let mut host = HostScan::default();
    host.scan(dir, 0);
    let client = manifest.get("dsh").and_then(|dsh| dsh.get("client"));
    let mut plugin = PluginTier {
        enabled: true,
        tier: Tier::Backend,
        bucket: "A".into(),
        layer: Layer::None,
        client_immediately: client.and_then(|client| client.get("immediately")).and_then(Value::as_bool).unwrap_or(false),
        needs_node_at_boot: host_entry(dir, &manifest),
        slots: Vec::new(),
        route_prefixes: host.route_prefixes.into_iter().collect(),
        dom_anchors: Vec::new(),
        tier0_tokens: Tier0Tokens::default(),
        last_measured_rects: BTreeMap::new(),
        slot_routes: Vec::new(),
        page_route: None,
        page_signals: Vec::new(),
        index_inject: host.index_inject,
        version,
        digest,
        failure: None,
    };
    let mut styles = host.styles;
    let mut anchors = BTreeSet::new();
    let mut underlay_source = false;
    if let Some(entry) = client_entry(dir, &manifest) {
        let raw = match read_source(&entry) {
            Ok(raw) => raw,
            Err(error) => return PluginTier::unclassified(true, plugin.version, error.to_string()),
        };
        let source = scan::Source::new(&raw);
        let mut slot_ranges = Vec::new();
        for registration in source.registrations() {
            let ranges = source.reached(&[registration.span]);
            let findings = source.findings(&ranges);
            slot_ranges.extend(ranges);
            anchors.extend(findings.selectors.iter().cloned());
            anchors.extend(findings.anchors);
            let route = if findings.signals.is_empty() { Route::NativeJsc } else { Route::Webview };
            let known = plugin
                .slot_routes
                .iter_mut()
                .find(|known| known.slot == registration.slot && known.declared == registration.declared);
            match known {
                Some(known) => {
                    known.route = known.route.max(route);
                    known.signals = known.signals.iter().copied().chain(findings.signals).collect::<BTreeSet<_>>().into_iter().collect();
                    known.selectors = known.selectors.iter().cloned().chain(findings.selectors).collect::<BTreeSet<_>>().into_iter().collect();
                }
                None => plugin.slot_routes.push(SlotRoute {
                    slot: registration.slot,
                    declared: registration.declared,
                    route,
                    signals: findings.signals.into_iter().collect(),
                    selectors: findings.selectors.into_iter().collect(),
                }),
            }
        }
        let page = source.outside(&slot_ranges);
        anchors.extend(page.selectors.iter().cloned());
        anchors.extend(page.anchors);
        if !page.signals.is_empty() {
            plugin.page_route = Some(Route::Webview);
            plugin.page_signals = page.signals.iter().copied().collect();
        }
        let all_signals = || plugin.page_signals.iter().chain(plugin.slot_routes.iter().flat_map(|slot| slot.signals.iter()));
        underlay_source = all_signals().any(|signal| matches!(signal, Signal::Webgl | Signal::Media)) && NEGATIVE_Z.is_match(&raw);
        styles.push(raw);
    }
    plugin.tier0_tokens = tokens(&styles);
    plugin.dom_anchors = anchors.into_iter().collect();
    let mut slots: Vec<String> = plugin.slot_routes.iter().filter(|route| !route.declared).map(|route| route.slot.clone()).collect();
    slots.dedup();
    plugin.slots = slots;
    let web = plugin.index_inject || plugin.page_route == Some(Route::Webview) || plugin.slot_routes.iter().any(|slot| slot.route == Route::Webview);
    (plugin.tier, plugin.bucket, plugin.layer) = if web {
        (Tier::Tier2Web, "D".into(), if underlay_source { Layer::UnderlayOverlay } else { Layer::Overlay })
    } else if !plugin.slot_routes.is_empty() {
        (Tier::Tier1Jsc, "C".into(), Layer::None)
    } else {
        (Tier::Backend, "A".into(), Layer::None)
    };
    plugin
}

#[derive(Default)]
struct HostScan {
    index_inject: bool,
    route_prefixes: BTreeSet<String>,
    styles: Vec<String>,
}

impl HostScan {
    fn scan(&mut self, dir: &Path, level: usize) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if path.is_dir() {
                if level < MAX_HOST_DEPTH && name != "node_modules" && name != ".git" {
                    self.scan(&path, level + 1);
                }
                continue;
            }
            let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
            let Ok(text) = (if matches!(extension, "js" | "mjs" | "cjs" | "css") { read_source(&path) } else { continue }) else {
                continue;
            };
            if extension == "css" {
                self.styles.push(text);
                continue;
            }
            self.index_inject |= text.contains("webserver/index-inject");
            if text.contains("webServer") {
                self.route_prefixes.extend(ROUTE_PREFIX.captures_iter(&text).map(|capture| capture[1].to_owned()));
            }
        }
    }
}

/// `:root` custom properties of the shared token families and `@font-face` families.
fn tokens(styles: &[String]) -> Tier0Tokens {
    let mut tokens = Tier0Tokens::default();
    for style in styles {
        for block in ROOT_BLOCK.captures_iter(style) {
            for var in CSS_VAR.captures_iter(&block[1]) {
                if TOKEN_PREFIXES.iter().any(|prefix| var[1].starts_with(prefix)) {
                    tokens.css_vars.insert(var[1].to_owned(), var[2].trim().to_owned());
                }
            }
        }
        tokens.fonts.extend(FONT_FACE.captures_iter(style).map(|font| font[1].trim().to_owned()));
    }
    tokens.fonts.sort_unstable();
    tokens.fonts.dedup();
    tokens
}

/// The package version and a digest of its manifest and client entry.
fn fingerprint(dir: &Path) -> Result<(Option<String>, String), TierIndexError> {
    let manifest_path = dir.join("package.json");
    let manifest_bytes =
        fs::read(&manifest_path).map_err(|source| TierIndexError::Read { path: manifest_path.clone(), source })?;
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).map_err(|source| TierIndexError::Parse { path: manifest_path, source })?;
    let mut hasher = Sha256::new();
    hasher.update(CLASSIFIER_REVISION);
    hasher.update(&manifest_bytes);
    if let Some(entry) = client_entry(dir, &manifest) {
        let bytes = fs::read(&entry).map_err(|source| TierIndexError::Read { path: entry, source })?;
        hasher.update(&bytes);
    }
    let version = manifest.get("version").and_then(Value::as_str).map(str::to_owned);
    Ok((version, hex(&hasher.finalize())))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn export_target(value: &Value) -> Option<&str> {
    value
        .as_str()
        .or_else(|| ["browser", "import", "default"].iter().find_map(|key| value.get(key).and_then(export_target)))
}

/// The browser entry of the package's client half.
fn client_entry(dir: &Path, manifest: &Value) -> Option<PathBuf> {
    let exported = manifest.get("exports").and_then(|exports| exports.get("./client")).and_then(export_target);
    exported
        .into_iter()
        .chain(["lib/client.js", "lib/client.mjs", "dist/client.js", "src/client/index.js", "src/client.js"])
        .map(|relative| dir.join(relative.trim_start_matches("./")))
        .find(|path| path.is_file())
}

/// Whether the package has a Host entry, which the Node worker loads at boot.
fn host_entry(dir: &Path, manifest: &Value) -> bool {
    let exported = manifest.get("exports").and_then(|exports| exports.get(".").or(Some(exports))).and_then(export_target);
    let main = manifest.get("main").and_then(Value::as_str);
    exported.into_iter().chain(main).chain(["index.js", "lib/index.js"]).any(|relative| dir.join(relative.trim_start_matches("./")).is_file())
}

fn read_source(path: &Path) -> Result<String, TierIndexError> {
    let read = |source| TierIndexError::Read { path: path.to_owned(), source };
    let length = fs::metadata(path).map_err(read)?.len();
    if length > MAX_SOURCE_BYTES {
        return Err(read(io::Error::other(format!("{length} bytes exceeds the {MAX_SOURCE_BYTES}-byte scan limit"))));
    }
    let bytes = fs::read(path).map_err(read)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_json(path: &Path) -> Result<Value, TierIndexError> {
    let text = fs::read_to_string(path).map_err(|source| TierIndexError::Read { path: path.to_owned(), source })?;
    serde_json::from_str(&text).map_err(|source| TierIndexError::Parse { path: path.to_owned(), source })
}

#[cfg(test)]
mod tests;
