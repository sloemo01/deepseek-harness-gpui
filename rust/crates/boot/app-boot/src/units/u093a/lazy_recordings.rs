//! Per-profile registration recordings and lazy-eligibility decisions for the
//! on-demand loader. The store is a cache: every read validates the key and
//! format, and damaged entries are deleted rather than surfaced as boot errors.

use dsh_cordis::{
    js_bridge::{
        JsActivation, JsCaptureOrderEntry, JsCommandCapture, JsGuardVerdict, JsLazyModule,
        JsLazySnapshot, JsLlmAdapterCapture, JsLlmDirectoryCapture, JsPromptSectionCapture,
        JsToolCapture, JsWebIndexTapCapture, JsWebRouteCapture, JsWebUpgradeCapture,
    },
    lazy_map::{GuardTier, tier_of_violations},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Digest as _;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

pub const LAZY_RECORDING_FORMAT_VERSION: u32 = 5;
pub const LAZY_RECORDING_DIRECTORY: &str = "cache/lazy-recordings";
const PROMOTED_FILE: &str = "promoted-keys.json";
const PROMOTED_STORE_VERSION: u32 = 2;
const PACKAGE_HASH_FILE: &str = "package-hashes.json";
const PACKAGE_HASH_CACHE_VERSION: u32 = 1;
const LATE_VIOLATION_FILE: &str = "late-violations.json";
const LATE_VIOLATION_STORE_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LazyRecordingKeyInputs {
    pub row: String,
    pub specifier: String,
    pub routing_scope: Option<String>,
    pub package_content_hash: String,
    pub config_hash: String,
    pub dsh_version: String,
    pub recording_format_version: u32,
}

impl LazyRecordingKeyInputs {
    pub fn new(
        row: &str,
        specifier: &str,
        routing_scope: Option<String>,
        package_content_hash: String,
        config: &Value,
        dsh_version: String,
    ) -> Self {
        Self {
            row: row.to_owned(),
            specifier: specifier.to_owned(),
            routing_scope,
            package_content_hash,
            config_hash: hash_config(config),
            dsh_version,
            recording_format_version: LAZY_RECORDING_FORMAT_VERSION,
        }
    }

    pub fn key(&self) -> String {
        let mut hasher = sha2::Sha256::new();
        for part in [
            self.row.as_str(),
            self.specifier.as_str(),
            self.routing_scope.as_deref().unwrap_or(""),
            self.package_content_hash.as_str(),
            self.config_hash.as_str(),
            self.dsh_version.as_str(),
            &self.recording_format_version.to_string(),
        ] {
            hash_part(&mut hasher, part.as_bytes());
        }
        hex(&hasher.finalize())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LazyRegistrationOrderEntry {
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub sequence: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LazyRecordingCaptures {
    #[serde(default)]
    pub tools: Vec<JsToolCapture>,
    #[serde(default)]
    pub commands: Vec<JsCommandCapture>,
    #[serde(default)]
    pub prompt_sections: Vec<JsPromptSectionCapture>,
    #[serde(default)]
    pub web_routes: Vec<JsWebRouteCapture>,
    #[serde(default)]
    pub web_index_taps: Vec<JsWebIndexTapCapture>,
    #[serde(default)]
    pub llm_adapters: Vec<JsLlmAdapterCapture>,
    #[serde(default)]
    pub llm_directories: Vec<JsLlmDirectoryCapture>,
    #[serde(default)]
    pub web_upgrades: Vec<JsWebUpgradeCapture>,
    #[serde(default)]
    pub agent_presets: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LazyRecording {
    pub format_version: u32,
    pub key: String,
    pub key_inputs: LazyRecordingKeyInputs,
    pub guard_verdict: JsGuardVerdict,
    pub other_effects: Option<usize>,
    pub provided_service_count: usize,
    pub resolved_name: String,
    pub declared_inject: Vec<String>,
    pub registration_order: Vec<LazyRegistrationOrderEntry>,
    pub captures: LazyRecordingCaptures,
}

impl LazyRecording {
    /// The subset the transitional in-worker stand-in path can replay. This is
    /// deliberately narrower than the host-side decision data: scoped captures,
    /// prompt sections (a tool's guidance included), routes, adapters and presets stay resident there even
    /// when the recording itself is valid for the later host mirror path.
    pub fn transitional_snapshot(&self) -> Option<JsLazySnapshot> {
        if self.captures.prompt_sections.is_empty()
            && self.captures.web_routes.is_empty()
            && self.captures.web_index_taps.is_empty()
            && self.captures.llm_adapters.is_empty()
            && self.captures.llm_directories.is_empty()
            && self.captures.web_upgrades.is_empty()
            && self.captures.agent_presets.is_empty()
            && self
                .captures
                .tools
                .iter()
                .all(|tool| tool.routing_key.is_none() && !tool.has_when && tool.guidance.is_none())
            && self
                .captures
                .commands
                .iter()
                .all(|command| command.routing_key.is_none())
        {
            Some(JsLazySnapshot {
                resolved_name: self.resolved_name.clone(),
                declared_inject: self.declared_inject.clone(),
                tools: self.captures.tools.clone(),
                commands: self.captures.commands.clone(),
            })
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LazyDecision {
    NoRecording,
    AsleepCandidate { key: String },
    SessionLazyCandidate { key: String, events: Vec<String> },
    Resident { key: String, reasons: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LazyDecisionLookup {
    pub row: String,
    pub specifier: String,
    pub routing_scope: Option<String>,
    pub config_hash: String,
}

impl LazyDecisionLookup {
    pub fn new(row: &str, specifier: &str, routing_scope: Option<String>, config: &Value) -> Self {
        Self {
            row: row.to_owned(),
            specifier: specifier.to_owned(),
            routing_scope,
            config_hash: hash_config(config),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LazyBootDecision {
    pub decision: LazyDecision,
    pub lazy_module: Option<JsLazyModule>,
}

#[derive(Clone)]
pub struct LazyBootSnapshot {
    store: LazyRecordingStore,
    decisions: Arc<RwLock<HashMap<LazyDecisionLookup, LazyBootDecision>>>,
}

impl LazyBootSnapshot {
    pub fn new(store: LazyRecordingStore) -> Self {
        Self {
            store,
            decisions: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn store(&self) -> &LazyRecordingStore {
        &self.store
    }

    pub fn insert(&self, lookup: LazyDecisionLookup, decision: LazyBootDecision) {
        self.decisions
            .write()
            .expect("lazy boot decision snapshot poisoned")
            .insert(lookup, decision);
    }

    pub fn decision(
        &self,
        row: &str,
        specifier: &str,
        routing_scope: Option<String>,
        config: &Value,
    ) -> Option<LazyBootDecision> {
        if !row_may_sleep(specifier) {
            return None;
        }
        let mut decision = self
            .decisions
            .read()
            .expect("lazy boot decision snapshot poisoned")
            .get(&LazyDecisionLookup::new(
                row,
                specifier,
                routing_scope,
                config,
            ))
            .cloned()?;
        if let Some(module) = &decision.lazy_module
            && (self.store.read(&module.key).is_none() || self.store.is_promoted(&module.key))
        {
            decision.lazy_module = None;
        }
        Some(decision)
    }
}

fn hash_part(hasher: &mut sha2::Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn write_canonical_json(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
        Value::Number(value) => out.push_str(&value.to_string()),
        Value::String(value) => out.push_str(&serde_json::to_string(value).expect("string json")),
        Value::Array(values) => {
            out.push('[');
            for (index, value) in values.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_canonical_json(value, out);
            }
            out.push(']');
        }
        Value::Object(values) => {
            out.push('{');
            let mut keys = values.keys().collect::<Vec<_>>();
            keys.sort();
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(key).expect("key json"));
                out.push(':');
                write_canonical_json(&values[key], out);
            }
            out.push('}');
        }
    }
}

/// Hash a resolved configuration value without persisting any of its values.
pub fn hash_config(config: &Value) -> String {
    let mut canonical = String::new();
    write_canonical_json(config, &mut canonical);
    let mut hasher = sha2::Sha256::new();
    hash_part(&mut hasher, canonical.as_bytes());
    hex(&hasher.finalize())
}

fn package_dir_of(entry_file: &Path) -> Option<PathBuf> {
    entry_file
        .ancestors()
        .skip(1)
        .find(|dir| dir.join("package.json").is_file())
        .map(Path::to_path_buf)
}

fn hash_file_tree(dir: &Path, base: &Path, hasher: &mut sha2::Sha256) -> Option<()> {
    let mut entries = fs::read_dir(dir)
        .ok()?
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let metadata = fs::symlink_metadata(&path).ok()?;
        let relative = path
            .strip_prefix(base)
            .ok()?
            .to_string_lossy()
            .replace('\\', "/");
        hash_part(hasher, relative.as_bytes());
        if metadata.file_type().is_symlink() {
            hash_part(hasher, b"symlink");
            hash_part(
                hasher,
                fs::read_link(&path).ok()?.to_string_lossy().as_bytes(),
            );
        } else if metadata.is_dir() {
            hash_part(hasher, b"dir");
            hash_file_tree(&path, base, hasher)?;
        } else if metadata.is_file() {
            hash_part(hasher, b"file");
            hash_part(hasher, &fs::read(&path).ok()?);
        }
    }
    Some(())
}

/// Hash the package's complete installed file set. `.git` metadata is a
/// checkout artifact rather than package payload; local checkouts never sleep.
pub fn package_content_hash(entry_file: &Path) -> Option<String> {
    let entry_file = fs::canonicalize(entry_file).ok()?;
    let package_dir = package_dir_of(&entry_file)?;
    let mut hasher = sha2::Sha256::new();
    hash_part(
        &mut hasher,
        entry_file
            .strip_prefix(&package_dir)
            .ok()?
            .to_string_lossy()
            .as_bytes(),
    );
    hash_file_tree(&package_dir, &package_dir, &mut hasher)?;
    Some(hex(&hasher.finalize()))
}

/// Filesystem-linked development entries never sleep: their package identity is
/// the mutable path itself, not an installed artifact with a stable file set.
pub fn local_path_specifier(specifier: &str) -> bool {
    specifier.starts_with("./")
        || specifier.starts_with("../")
        || specifier.starts_with("file:")
        || Path::new(specifier).is_absolute()
}

pub fn contains_js_expr(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(contains_js_expr),
        Value::Object(items) => {
            items.contains_key("__jsExpr") || items.values().any(contains_js_expr)
        }
        _ => false,
    }
}

pub fn entry_file_path(specifier: &str) -> Option<PathBuf> {
    if let Ok(url) = url::Url::parse(specifier)
        && url.scheme() == "file"
    {
        return url.to_file_path().ok();
    }
    let path = PathBuf::from(specifier);
    path.is_absolute().then_some(path)
}

fn export_target(value: &Value) -> Option<&str> {
    match value {
        Value::String(target) => Some(target),
        Value::Object(conditions) => ["import", "node", "default"]
            .iter()
            .find_map(|key| conditions.get(*key).and_then(export_target)),
        _ => None,
    }
}

// The loader and all recording paths share the same admission rule.
pub use dsh_vendor_loader::units::u101b::row_may_sleep;

fn package_specifier(specifier: &str) -> Option<(String, String)> {
    if local_path_specifier(specifier) || specifier.contains(':') {
        return None;
    }
    let parts = specifier.split('/').collect::<Vec<_>>();
    let valid = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
    };
    let (root, rest) = if specifier.starts_with('@') {
        if parts.len() < 2 || !valid(parts[0].trim_start_matches('@')) || !valid(parts[1]) {
            return None;
        }
        (format!("{}/{}", parts[0], parts[1]), &parts[2..])
    } else {
        if parts.is_empty() || !valid(parts[0]) {
            return None;
        }
        (parts[0].to_owned(), &parts[1..])
    };
    if !rest.iter().all(|part| valid(part)) {
        return None;
    }
    let export_key = if rest.is_empty() {
        ".".to_owned()
    } else {
        format!("./{}", rest.join("/"))
    };
    Some((root, export_key))
}

fn package_entrypoint(package_dir: &Path, export_key: &str) -> Option<PathBuf> {
    let manifest: Value =
        serde_json::from_slice(&fs::read(package_dir.join("package.json")).ok()?).ok()?;
    let target = manifest
        .get("exports")
        .and_then(|exports| exports.get(export_key))
        .and_then(export_target)
        .or_else(|| {
            (export_key == ".")
                .then(|| manifest.get("main").and_then(Value::as_str))
                .flatten()
        })?;
    if !target.starts_with("./") || target.split('/').any(|part| part == "..") {
        return None;
    }
    let path = package_dir.join(target.strip_prefix("./")?);
    path.is_file().then_some(path)
}

/// Resolve the file a row imports. Installed package rows can cross the
/// loader as bare package specifiers; their stable content identity still
/// comes from the package file set below the resolution base.
pub fn resolve_entry_file(specifier: &str, base_url: Option<&str>) -> Option<PathBuf> {
    if let Some(path) = entry_file_path(specifier) {
        return Some(path);
    }
    let (root, export_key) = package_specifier(specifier)?;
    let base = Path::new(base_url?);
    let nested = base.join("node_modules").join(&root);
    for package_dir in [nested, base.to_path_buf()] {
        if package_dir.join("package.json").is_file()
            && let Some(path) = package_entrypoint(&package_dir, &export_key)
        {
            return Some(path);
        }
    }
    None
}

fn callback_sequence(callback_id: &str) -> Option<u64> {
    callback_id.rsplit('-').next()?.parse().ok()
}

fn order_entry(kind: &str, name: String, callback_id: &str) -> LazyRegistrationOrderEntry {
    LazyRegistrationOrderEntry {
        kind: kind.to_owned(),
        name,
        sequence: callback_sequence(callback_id),
    }
}

pub fn registration_order(activation: &JsActivation) -> Vec<LazyRegistrationOrderEntry> {
    if !activation.capture_order.is_empty() {
        return activation
            .capture_order
            .iter()
            .map(|entry| LazyRegistrationOrderEntry {
                kind: entry.kind.clone(),
                name: entry.name.clone(),
                sequence: Some(entry.sequence),
            })
            .collect();
    }
    let mut rows = Vec::new();
    rows.extend(
        activation
            .tool_captures
            .iter()
            .map(|capture| order_entry("tool", capture.name.clone(), &capture.callback_id)),
    );
    rows.extend(
        activation
            .command_captures
            .iter()
            .map(|capture| order_entry("command", capture.name.clone(), &capture.callback_id)),
    );
    rows.extend(
        activation.prompt_section_captures.iter().map(|capture| {
            order_entry("promptSection", capture.name.clone(), &capture.callback_id)
        }),
    );
    rows.extend(
        activation
            .web_route_captures
            .iter()
            .map(|capture| order_entry("webRoute", capture.path.clone(), &capture.callback_id)),
    );
    rows.extend(activation.web_index_tap_captures.iter().map(|capture| {
        order_entry(
            "webIndexTap",
            capture.callback_id.clone(),
            &capture.callback_id,
        )
    }));
    rows.extend(activation.llm_adapter_captures.iter().map(|capture| {
        order_entry(
            "llmAdapter",
            capture.providers.join(","),
            &capture.callback_id,
        )
    }));
    rows.extend(
        activation
            .web_upgrade_captures
            .iter()
            .map(|capture| order_entry("webUpgrade", capture.path.clone(), &capture.callback_id)),
    );
    rows.sort_by_key(|row| row.sequence.unwrap_or(u64::MAX));
    rows
}

pub fn captures_of(activation: &JsActivation) -> LazyRecordingCaptures {
    LazyRecordingCaptures {
        tools: activation.tool_captures.clone(),
        commands: activation.command_captures.clone(),
        prompt_sections: activation.prompt_section_captures.clone(),
        web_routes: activation.web_route_captures.clone(),
        web_index_taps: activation.web_index_tap_captures.clone(),
        llm_adapters: activation.llm_adapter_captures.clone(),
        llm_directories: activation.llm_directory_captures.clone(),
        web_upgrades: activation.web_upgrade_captures.clone(),
        agent_presets: activation.agent_preset_captures.clone(),
    }
}

pub fn guard_verdict_of(activation: &JsActivation) -> JsGuardVerdict {
    activation
        .guard_verdict
        .clone()
        .unwrap_or_else(|| JsGuardVerdict {
            resident: true,
            violations: vec!["guardVerdict.missing".to_owned()],
        })
}

fn push_reason(reasons: &mut Vec<String>, reason: impl Into<String>) {
    let reason = reason.into();
    if !reasons.contains(&reason) {
        reasons.push(reason);
    }
}

fn recording_from_activation_parts(
    row: &str,
    specifier: &str,
    routing_scope: Option<String>,
    package_content_hash: String,
    config: &Value,
    activation: &JsActivation,
) -> LazyRecording {
    let inputs = LazyRecordingKeyInputs::new(
        row,
        specifier,
        routing_scope,
        package_content_hash,
        config,
        super::compatibility::dsh_runtime_version(),
    );
    let key = inputs.key();
    LazyRecording {
        format_version: LAZY_RECORDING_FORMAT_VERSION,
        key,
        key_inputs: inputs,
        guard_verdict: guard_verdict_of(activation),
        other_effects: activation.other_effects,
        provided_service_count: activation.provided_services.len(),
        resolved_name: activation.resolved_name.clone(),
        declared_inject: activation.declared_inject.clone(),
        registration_order: registration_order(activation),
        captures: captures_of(activation),
    }
}

pub fn recording_from_activation(
    row: &str,
    specifier: &str,
    base_url: Option<&str>,
    routing_scope: Option<String>,
    config: &Value,
    activation: &JsActivation,
) -> Option<LazyRecording> {
    if base_url.is_none() && local_path_specifier(specifier) {
        return None;
    }
    let entry_file = resolve_entry_file(specifier, base_url)?;
    let package_content_hash = package_content_hash(&entry_file)?;
    Some(recording_from_activation_parts(
        row,
        specifier,
        routing_scope,
        package_content_hash,
        config,
        activation,
    ))
}

pub fn cached_recording_package_identity(
    store: &LazyRecordingStore,
    specifier: &str,
    base_url: Option<&str>,
) -> Option<(String, String)> {
    if base_url.is_none() && local_path_specifier(specifier) {
        return None;
    }
    let entry_file = resolve_entry_file(specifier, base_url)?;
    let package_content_hash = store.package_content_hash_cached(&entry_file)?;
    Some((specifier.to_owned(), package_content_hash))
}

pub fn cached_recording_from_activation(
    store: &LazyRecordingStore,
    row: &str,
    specifier: &str,
    base_url: Option<&str>,
    routing_scope: Option<String>,
    config: &Value,
    activation: &JsActivation,
) -> Option<LazyRecording> {
    if base_url.is_none() && local_path_specifier(specifier) {
        return None;
    }
    let entry_file = resolve_entry_file(specifier, base_url)?;
    let package_content_hash = store.package_content_hash_cached(&entry_file)?;
    Some(recording_from_activation_parts(
        row,
        specifier,
        routing_scope,
        package_content_hash,
        config,
        activation,
    ))
}

fn capture_resident_reasons(
    captures: &LazyRecordingCaptures,
    provided_service_count: usize,
) -> Vec<String> {
    let mut reasons = Vec::new();
    if provided_service_count > 0 {
        push_reason(&mut reasons, "ctx.provide");
    }
    for tool in &captures.tools {
        if tool.has_when {
            push_reason(
                &mut reasons,
                format!("tools.register:{}:hasWhen", tool.name),
            );
        }
    }
    for section in &captures.prompt_sections {
        if section.static_text.is_none() {
            push_reason(
                &mut reasons,
                format!("systemPrompt.section:{}:dynamicText", section.name),
            );
        }
    }
    if !captures.web_routes.is_empty() {
        push_reason(&mut reasons, "webServer.register");
    }
    if !captures.web_index_taps.is_empty() {
        push_reason(&mut reasons, "webServer.tapIndex");
    }
    if !captures.web_upgrades.is_empty() {
        push_reason(&mut reasons, "webServer.registerUpgrade");
    }
    if !captures.llm_adapters.is_empty() {
        push_reason(&mut reasons, "llm.registerAdapter");
    }
    if !captures.llm_directories.is_empty() {
        push_reason(&mut reasons, "llm.registerConfigurableProviders");
    }
    if !captures.agent_presets.is_empty() {
        push_reason(&mut reasons, "agentPresets.register");
    }
    reasons.sort();
    reasons
}

pub enum LazyTierDecision {
    Asleep,
    SessionLazy { events: Vec<String> },
    Resident { reasons: Vec<String> },
}

fn listener_event(violation: &str) -> Option<&str> {
    violation
        .strip_prefix("ctx.on:")
        .or_else(|| violation.strip_prefix("ctx.once:"))
}

fn host_session_scoped_event(event: &str) -> bool {
    if matches!(event, "tools/pre-execute" | "tools/post-execute") {
        return true;
    }
    tier_of_violations(&[format!("ctx.on:{event}")]) == GuardTier::SessionLazy
}

fn host_guard_tier(violations: &[String]) -> GuardTier {
    match tier_of_violations(violations) {
        GuardTier::Resident
            if !violations.is_empty()
                && violations.iter().all(|violation| {
                    listener_event(violation).is_some_and(host_session_scoped_event)
                }) =>
        {
            GuardTier::SessionLazy
        }
        tier => tier,
    }
}

pub fn recording_tier(recording: &LazyRecording) -> LazyTierDecision {
    let capture_reasons =
        capture_resident_reasons(&recording.captures, recording.provided_service_count);
    let guard_tier = host_guard_tier(&recording.guard_verdict.violations);
    if !capture_reasons.is_empty() {
        let mut reasons = capture_reasons;
        for violation in &recording.guard_verdict.violations {
            push_reason(&mut reasons, violation.clone());
        }
        reasons.sort();
        return LazyTierDecision::Resident { reasons };
    }
    match guard_tier {
        GuardTier::Asleep => LazyTierDecision::Asleep,
        GuardTier::SessionLazy => LazyTierDecision::SessionLazy {
            events: recording.guard_verdict.violations.clone(),
        },
        GuardTier::Resident => LazyTierDecision::Resident {
            reasons: recording.guard_verdict.violations.clone(),
        },
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PromotedStore {
    version: u32,
    keys: BTreeSet<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct LateViolationStore {
    version: u32,
    entries: BTreeMap<String, BTreeSet<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackageHashEntry {
    package_dir: String,
    entry: String,
    name: String,
    version: String,
    content_hash: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PackageHashStore {
    version: u32,
    entries: BTreeMap<String, PackageHashEntry>,
}

struct PackageIdentity {
    package_dir: PathBuf,
    entry: String,
    name: String,
    version: String,
}

fn package_identity(entry_file: &Path) -> Option<PackageIdentity> {
    let entry_file = fs::canonicalize(entry_file).ok()?;
    let package_dir = package_dir_of(&entry_file)?;
    let manifest: Value =
        serde_json::from_slice(&fs::read(package_dir.join("package.json")).ok()?).ok()?;
    let name = manifest.get("name")?.as_str()?.to_owned();
    let version = manifest.get("version")?.as_str()?.to_owned();
    let entry = entry_file
        .strip_prefix(&package_dir)
        .ok()?
        .to_string_lossy()
        .replace('\\', "/");
    Some(PackageIdentity {
        package_dir,
        entry,
        name,
        version,
    })
}

pub fn installed_package_path(path: &Path) -> bool {
    path.components()
        .any(|component| component.as_os_str() == "node_modules")
}

fn package_hash_cache_key(identity: &PackageIdentity) -> String {
    let mut hasher = sha2::Sha256::new();
    for part in [
        identity.package_dir.to_string_lossy().as_ref(),
        identity.entry.as_str(),
        identity.name.as_str(),
        identity.version.as_str(),
    ] {
        hash_part(&mut hasher, part.as_bytes());
    }
    hex(&hasher.finalize())
}

fn read_package_hash_store(root: &Path) -> BTreeMap<String, PackageHashEntry> {
    fs::read(root.join(PACKAGE_HASH_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<PackageHashStore>(&bytes).ok())
        .filter(|store| store.version == PACKAGE_HASH_CACHE_VERSION)
        .map(|store| store.entries)
        .unwrap_or_default()
}

fn late_identity(specifier: &str, package_content_hash: &str) -> String {
    serde_json::json!([specifier, package_content_hash]).to_string()
}

fn read_late_violation_store(root: &Path) -> BTreeMap<String, BTreeSet<String>> {
    fs::read(root.join(LATE_VIOLATION_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<LateViolationStore>(&bytes).ok())
        .filter(|store| store.version == LATE_VIOLATION_STORE_VERSION)
        .map(|store| store.entries)
        .unwrap_or_default()
}

fn read_promoted(root: &Path) -> BTreeSet<String> {
    fs::read(root.join(PROMOTED_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<PromotedStore>(&bytes).ok())
        .filter(|store| store.version == PROMOTED_STORE_VERSION)
        .map(|store| store.keys)
        .unwrap_or_default()
}

fn write_late_violation_store(root: &Path, entries: BTreeMap<String, BTreeSet<String>>) {
    let _ = fs::create_dir_all(root);
    let store = LateViolationStore {
        version: LATE_VIOLATION_STORE_VERSION,
        entries,
    };
    let temp = root.join(format!("{LATE_VIOLATION_FILE}.tmp"));
    if fs::write(
        &temp,
        serde_json::to_vec_pretty(&store).expect("late violation json"),
    )
    .is_ok()
    {
        let _ = fs::rename(temp, root.join(LATE_VIOLATION_FILE));
    }
}

fn read_recording_index(
    root: &Path,
) -> (
    HashMap<String, BTreeSet<String>>,
    HashMap<String, BTreeSet<String>>,
    HashMap<String, LazyRecording>,
) {
    let mut rows = HashMap::<String, BTreeSet<String>>::new();
    let mut specifiers = HashMap::<String, BTreeSet<String>>::new();
    let mut recordings = HashMap::new();
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Some(key) = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .map(str::to_owned)
            else {
                continue;
            };
            if let Ok(bytes) = fs::read(&path)
                && let Ok(recording) = serde_json::from_slice::<LazyRecording>(&bytes)
                && LazyRecordingStore::valid(&recording, &key)
            {
                rows.entry(recording.key_inputs.row.clone())
                    .or_default()
                    .insert(recording.key.clone());
                specifiers
                    .entry(recording.key_inputs.specifier.clone())
                    .or_default()
                    .insert(recording.key.clone());
                recordings.insert(key, recording);
            }
        }
    }
    (rows, specifiers, recordings)
}

#[derive(Clone)]
pub struct LazyRecordingStore {
    root: PathBuf,
    package_hashes: Arc<RwLock<BTreeMap<String, PackageHashEntry>>>,
    package_hashes_dirty: Arc<AtomicBool>,
    recordings: Arc<RwLock<HashMap<String, LazyRecording>>>,
    row_keys: Arc<RwLock<HashMap<String, BTreeSet<String>>>>,
    specifier_keys: Arc<RwLock<HashMap<String, BTreeSet<String>>>>,
    late_violations: Arc<RwLock<BTreeMap<String, BTreeSet<String>>>>,
    promoted: Arc<RwLock<BTreeSet<String>>>,
}

impl LazyRecordingStore {
    pub fn new(profile_dir: &Path) -> Self {
        let root = profile_dir.join(LAZY_RECORDING_DIRECTORY);
        let package_hashes = read_package_hash_store(&root);
        let late_violations = read_late_violation_store(&root);
        let promoted = read_promoted(&root);
        let (row_keys, specifier_keys, recordings) = read_recording_index(&root);
        Self {
            root,
            package_hashes: Arc::new(RwLock::new(package_hashes)),
            package_hashes_dirty: Arc::new(AtomicBool::new(false)),
            recordings: Arc::new(RwLock::new(recordings)),
            row_keys: Arc::new(RwLock::new(row_keys)),
            specifier_keys: Arc::new(RwLock::new(specifier_keys)),
            late_violations: Arc::new(RwLock::new(late_violations)),
            promoted: Arc::new(RwLock::new(promoted)),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn flush_package_hashes(&self) {
        if !self.package_hashes_dirty.swap(false, Ordering::Relaxed) {
            return;
        }
        let mut entries = read_package_hash_store(&self.root);
        entries.extend(
            self.package_hashes
                .read()
                .expect("package hash cache poisoned")
                .clone(),
        );
        let store = PackageHashStore {
            version: PACKAGE_HASH_CACHE_VERSION,
            entries,
        };
        let temp = self.root.join(format!("{PACKAGE_HASH_FILE}.tmp"));
        if fs::create_dir_all(&self.root).is_ok()
            && fs::write(
                &temp,
                serde_json::to_vec_pretty(&store).expect("package hash json"),
            )
            .is_ok()
        {
            let _ = fs::rename(temp, self.root.join(PACKAGE_HASH_FILE));
        }
    }

    /// Hash an installed package once per immutable package path/version and
    /// reuse that memo on later boots. Mutable local paths bypass the memo and
    /// keep the full content read on every use.
    pub fn package_content_hash_cached(&self, entry_file: &Path) -> Option<String> {
        let identity = package_identity(entry_file)?;
        if !installed_package_path(&identity.package_dir) {
            return package_content_hash(entry_file);
        }
        let cache_key = package_hash_cache_key(&identity);
        if let Some(entry) = self
            .package_hashes
            .read()
            .expect("package hash cache poisoned")
            .get(&cache_key)
        {
            return Some(entry.content_hash.clone());
        }
        let content_hash = package_content_hash(entry_file)?;
        let entry = PackageHashEntry {
            package_dir: identity.package_dir.to_string_lossy().into_owned(),
            entry: identity.entry,
            name: identity.name,
            version: identity.version,
            content_hash: content_hash.clone(),
        };
        self.package_hashes
            .write()
            .expect("package hash cache poisoned")
            .insert(cache_key, entry);
        self.package_hashes_dirty.store(true, Ordering::Relaxed);
        Some(content_hash)
    }

    fn index_insert(&self, row: &str, specifier: &str, key: &str) {
        self.row_keys
            .write()
            .expect("lazy recording row index poisoned")
            .entry(row.to_owned())
            .or_default()
            .insert(key.to_owned());
        self.specifier_keys
            .write()
            .expect("lazy recording specifier index poisoned")
            .entry(specifier.to_owned())
            .or_default()
            .insert(key.to_owned());
    }

    fn index_remove(&self, key: &str) {
        self.recordings
            .write()
            .expect("lazy recording cache poisoned")
            .remove(key);
        let mut rows = self
            .row_keys
            .write()
            .expect("lazy recording row index poisoned");
        rows.retain(|_, keys| {
            keys.remove(key);
            !keys.is_empty()
        });
        let mut specifiers = self
            .specifier_keys
            .write()
            .expect("lazy recording specifier index poisoned");
        specifiers.retain(|_, keys| {
            keys.remove(key);
            !keys.is_empty()
        });
    }

    fn recording_path(&self, key: &str) -> Option<PathBuf> {
        if key.len() != 64 || !key.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        Some(self.root.join(format!("{key}.json")))
    }

    fn valid(recording: &LazyRecording, key: &str) -> bool {
        recording.format_version == LAZY_RECORDING_FORMAT_VERSION
            && recording.key == key
            && recording.key_inputs.recording_format_version == LAZY_RECORDING_FORMAT_VERSION
            && recording.key_inputs.key() == key
    }

    pub fn read(&self, key: &str) -> Option<LazyRecording> {
        if let Some(recording) = self
            .recordings
            .read()
            .expect("lazy recording cache poisoned")
            .get(key)
        {
            return Some(recording.clone());
        }
        let path = self.recording_path(key)?;
        let bytes = fs::read(&path).ok()?;
        match serde_json::from_slice::<LazyRecording>(&bytes) {
            Ok(recording) if Self::valid(&recording, key) => {
                self.recordings
                    .write()
                    .expect("lazy recording cache poisoned")
                    .insert(key.to_owned(), recording.clone());
                Some(recording)
            }
            _ => {
                let _ = fs::remove_file(path);
                self.index_remove(key);
                None
            }
        }
    }

    pub fn write(&self, recording: &LazyRecording) -> std::io::Result<()> {
        fs::create_dir_all(&self.root)?;
        let Some(path) = self.recording_path(&recording.key) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid lazy recording key",
            ));
        };
        let temp = self.root.join(format!("{}.tmp", recording.key));
        fs::write(
            &temp,
            serde_json::to_vec_pretty(recording).expect("recording json"),
        )?;
        let result = fs::rename(temp, path);
        if result.is_ok() && Self::valid(recording, &recording.key) {
            self.recordings
                .write()
                .expect("lazy recording cache poisoned")
                .insert(recording.key.clone(), recording.clone());
            self.index_insert(
                &recording.key_inputs.row,
                &recording.key_inputs.specifier,
                &recording.key,
            );
        }
        result
    }

    pub fn delete(&self, key: &str) {
        if let Some(path) = self.recording_path(key) {
            let _ = fs::remove_file(path);
        }
        self.index_remove(key);
    }

    pub fn late_violations_for(&self, specifier: &str, package_content_hash: &str) -> Vec<String> {
        self.late_violations
            .read()
            .expect("late violation store poisoned")
            .get(&late_identity(specifier, package_content_hash))
            .map(|violations| violations.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Permanently retire one plugin content version after the worker reports a
    /// guard violation outside the activation capture window. Configuration,
    /// routing scope, runtime and recording-format changes do not reset the
    /// verdict; a package content change does because the violation may be fixed.
    pub fn invalidate_late(&self, specifier: &str, package_content_hash: &str, violation: &str) {
        self.retire_specifier_package(specifier, package_content_hash);
        let mut entries = self
            .late_violations
            .write()
            .expect("late violation store poisoned");
        if entries
            .entry(late_identity(specifier, package_content_hash))
            .or_default()
            .insert(violation.to_owned())
        {
            write_late_violation_store(&self.root, entries.clone());
        }
    }

    fn retire_specifier_package(&self, specifier: &str, package_content_hash: &str) {
        let keys = self
            .specifier_keys
            .read()
            .expect("lazy recording specifier index poisoned")
            .get(specifier)
            .cloned()
            .unwrap_or_default();
        for key in keys {
            let forget = self.read(&key).is_none_or(|recording| {
                recording.key_inputs.package_content_hash == package_content_hash
            });
            if forget {
                self.delete(&key);
            }
        }
    }

    fn retire_row_scope(&self, row: &str, routing_scope: Option<&str>) {
        let keys = self
            .row_keys
            .read()
            .expect("lazy recording row index poisoned")
            .get(row)
            .cloned()
            .unwrap_or_default();
        for key in keys {
            let remove = self.read(&key).is_none_or(|recording| {
                recording.key_inputs.routing_scope.as_deref() == routing_scope
            });
            if remove {
                self.delete(&key);
            }
        }
    }

    fn promoted_path(&self) -> PathBuf {
        self.root.join(PROMOTED_FILE)
    }

    fn write_promoted(&self, keys: BTreeSet<String>) {
        let _ = fs::create_dir_all(&self.root);
        let memory_keys = keys.clone();
        let store = PromotedStore {
            version: PROMOTED_STORE_VERSION,
            keys,
        };
        let temp = self.root.join(format!("{PROMOTED_FILE}.tmp"));
        if fs::write(
            &temp,
            serde_json::to_vec_pretty(&store).expect("promoted json"),
        )
        .is_ok()
            && fs::rename(temp, self.promoted_path()).is_ok()
        {
            *self.promoted.write().expect("promoted key store poisoned") = memory_keys;
        }
    }

    pub fn is_promoted(&self, key: &str) -> bool {
        self.promoted
            .read()
            .expect("promoted key store poisoned")
            .contains(key)
    }

    pub fn promote(&self, key: &str) {
        self.delete(key);
        let mut keys = self
            .promoted
            .read()
            .expect("promoted key store poisoned")
            .clone();
        keys.insert(key.to_owned());
        self.write_promoted(keys);
    }

    pub fn record(&self, recording: LazyRecording) -> std::io::Result<()> {
        if self.is_promoted(&recording.key)
            || !self
                .late_violations_for(
                    &recording.key_inputs.specifier,
                    &recording.key_inputs.package_content_hash,
                )
                .is_empty()
        {
            return Ok(());
        }
        if self
            .read(&recording.key)
            .is_some_and(|existing| existing == recording)
        {
            self.flush_package_hashes();
            return Ok(());
        }
        self.retire_row_scope(
            &recording.key_inputs.row,
            recording.key_inputs.routing_scope.as_deref(),
        );
        let result = self.write(&recording);
        self.flush_package_hashes();
        result
    }

    pub fn decide_with_recording(
        &self,
        inputs: &LazyRecordingKeyInputs,
    ) -> (LazyDecision, Option<LazyRecording>) {
        let key = inputs.key();
        let late_violations =
            self.late_violations_for(&inputs.specifier, &inputs.package_content_hash);
        if !late_violations.is_empty() {
            return (
                LazyDecision::Resident {
                    key,
                    reasons: late_violations
                        .into_iter()
                        .map(|violation| format!("lateViolation:{violation}"))
                        .collect(),
                },
                None,
            );
        }
        if self.is_promoted(&key) {
            return (
                LazyDecision::Resident {
                    key,
                    reasons: vec!["registrationChange".to_owned()],
                },
                None,
            );
        }
        let Some(recording) = self.read(&key) else {
            return (LazyDecision::NoRecording, None);
        };
        let decision = match recording_tier(&recording) {
            LazyTierDecision::Asleep => LazyDecision::AsleepCandidate {
                key: key.to_owned(),
            },
            LazyTierDecision::SessionLazy { events } => LazyDecision::SessionLazyCandidate {
                key: key.to_owned(),
                events,
            },
            LazyTierDecision::Resident { reasons } => LazyDecision::Resident {
                key: key.to_owned(),
                reasons,
            },
        };
        (decision, Some(recording))
    }

    pub fn decide(&self, inputs: &LazyRecordingKeyInputs) -> LazyDecision {
        self.decide_with_recording(inputs).0
    }

    pub fn row_has_recording(&self, row: &str) -> bool {
        self.row_keys
            .read()
            .expect("lazy recording row index poisoned")
            .contains_key(row)
    }

    pub fn specifier_has_recording(&self, specifier: &str) -> bool {
        self.specifier_keys
            .read()
            .expect("lazy recording specifier index poisoned")
            .contains_key(specifier)
    }
}

/// Mount data for a row whose recording proves the asleep tier. Resolution and
/// hashing stay host-side, so a valid stand-in mount does not start the worker.
pub fn recorded_lazy_module(
    store: &LazyRecordingStore,
    row: &str,
    specifier: &str,
    base_url: Option<&str>,
    routing_scope: Option<String>,
    config: &Value,
) -> Option<JsLazyModule> {
    if !row_may_sleep(specifier) || contains_js_expr(config) || !store.row_has_recording(row) {
        return None;
    }
    let entry = resolve_entry_file(specifier, base_url)?;
    let content = store.package_content_hash_cached(&entry)?;
    let inputs = LazyRecordingKeyInputs::new(
        row,
        specifier,
        routing_scope,
        content,
        config,
        super::compatibility::dsh_runtime_version(),
    );
    let key = inputs.key();
    let (decision, recording) = store.decide_with_recording(&inputs);
    if !matches!(decision, LazyDecision::AsleepCandidate { .. }) {
        return None;
    }
    let snapshot = recording?.transitional_snapshot()?;
    Some(JsLazyModule { key, snapshot })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn activation(guard: JsGuardVerdict) -> JsActivation {
        JsActivation {
            other_effects: Some(0),
            activation_id: "a".into(),
            resolved_name: "fixture".into(),
            failure: None,
            declared_inject: vec![],
            provided_services: Default::default(),
            effect_count: 0,
            logs: vec![],
            tool_captures: vec![],
            command_captures: vec![],
            prompt_section_captures: vec![],
            web_route_captures: vec![],
            web_index_tap_captures: vec![],
            llm_adapter_captures: vec![],
            llm_directory_captures: vec![],
            web_upgrade_captures: vec![],
            agent_preset_captures: vec![],
            capture_order: vec![],
            guard_verdict: Some(guard),
            listener_records: vec![],
        }
    }

    fn write_package(root: &Path) -> PathBuf {
        let package = root.join("node_modules/@deepseek-ai/fixture");
        fs::create_dir_all(package.join("lib")).unwrap();
        fs::write(
            package.join("package.json"),
            r#"{"name":"fixture","version":"1.0.0","main":"./lib/index.mjs"}"#,
        )
        .unwrap();
        let entry = package.join("lib/index.mjs");
        fs::write(&entry, "export function apply() {}").unwrap();
        entry
    }

    #[test]
    fn only_first_party_rows_may_sleep() {
        for specifier in [
            "@deepseek-ai/dsh-tool-bash",
            "@deepseek-ai/dsh-tool-bash/host",
            "/app/node_modules/@deepseek-ai/dsh-tool-bash/lib/index.js",
            "file:///app/node_modules/@deepseek-ai/dsh-tool-bash/lib/index.js",
        ] {
            assert!(row_may_sleep(specifier), "{specifier}");
        }
        for specifier in [
            "dsh-compat-probe",
            "@changfenhuang/dsh-genui",
            "@deepseek-ai-fan/dsh-tool",
            "/Users/me/@deepseek-ai/plugin/index.js",
            "/app/node_modules/@deepseek-ai/dsh-x/node_modules/other/index.js",
            "./plugin.mjs",
        ] {
            assert!(!row_may_sleep(specifier), "{specifier}");
        }
    }

    #[test]
    fn a_third_party_row_is_never_mounted_asleep() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        let package = root.path().join("node_modules/third-party");
        fs::create_dir_all(&package).unwrap();
        fs::write(
            package.join("package.json"),
            r#"{"name":"third-party","version":"1.0.0","main":"./index.mjs"}"#,
        )
        .unwrap();
        let entry = package.join("index.mjs");
        fs::write(&entry, "export function apply() {}").unwrap();
        let specifier = entry.to_string_lossy().into_owned();
        let base = root.path().to_string_lossy().into_owned();
        let recording = recording_from_activation(
            "row",
            &specifier,
            Some(&base),
            None,
            &json!({}),
            &activation(JsGuardVerdict {
                resident: false,
                violations: vec![],
            }),
        )
        .unwrap();
        store.record(recording.clone()).unwrap();
        assert!(matches!(
            store.decide(&recording.key_inputs),
            LazyDecision::AsleepCandidate { .. }
        ));
        assert!(recorded_lazy_module(&store, "row", &specifier, Some(&base), None, &json!({})).is_none());
    }

    #[test]
    fn config_hash_is_stable_and_never_exposes_values() {
        let secret = "secret-value-never-written";
        let a = hash_config(&json!({"token": secret, "nested": {"b": 2, "a": 1}}));
        let b = hash_config(&json!({"nested": {"a": 1, "b": 2}, "token": secret}));
        assert_eq!(a, b);
        let c = hash_config(&json!({"token": "different", "nested": {"a": 1, "b": 2}}));
        assert_ne!(a, c);
        assert!(!a.contains(secret));
    }

    #[test]
    fn package_hash_tracks_the_file_set() {
        let root = tempfile::tempdir().unwrap();
        let entry = write_package(root.path());
        let first = package_content_hash(&entry).unwrap();
        fs::write(entry.parent().unwrap().join("extra.txt"), "x").unwrap();
        let second = package_content_hash(&entry).unwrap();
        assert_ne!(first, second);
        fs::remove_file(entry.parent().unwrap().join("extra.txt")).unwrap();
        assert_eq!(first, package_content_hash(&entry).unwrap());
        let nested = entry
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("node_modules/nested/index.js");
        fs::create_dir_all(nested.parent().unwrap()).unwrap();
        fs::write(&nested, "module.exports = {}").unwrap();
        assert_ne!(first, package_content_hash(&entry).unwrap());
    }

    #[test]
    fn installed_package_hashes_are_memoized_as_immutable() {
        let root = tempfile::tempdir().unwrap();
        let entry = write_package(root.path());
        let store = LazyRecordingStore::new(root.path());
        let first = store.package_content_hash_cached(&entry).unwrap();
        assert_eq!(first, package_content_hash(&entry).unwrap());
        fs::write(&entry, "export function apply() { /* changed */ }").unwrap();
        assert_eq!(first, store.package_content_hash_cached(&entry).unwrap());
        store.flush_package_hashes();
        let reloaded = LazyRecordingStore::new(root.path());
        assert_eq!(first, reloaded.package_content_hash_cached(&entry).unwrap());
        assert!(store.root().join(PACKAGE_HASH_FILE).is_file());
    }

    #[test]
    fn mutable_local_package_hashes_bypass_the_immutable_memo() {
        let root = tempfile::tempdir().unwrap();
        let package = root.path().join("fixture");
        fs::create_dir_all(&package).unwrap();
        fs::write(
            package.join("package.json"),
            r#"{"name":"fixture","version":"1.0.0","main":"./index.mjs"}"#,
        )
        .unwrap();
        let entry = package.join("index.mjs");
        fs::write(&entry, "export function apply() {}").unwrap();
        let store = LazyRecordingStore::new(root.path());
        let first = store.package_content_hash_cached(&entry).unwrap();
        fs::write(&entry, "export function apply() { /* changed */ }").unwrap();
        assert_ne!(first, store.package_content_hash_cached(&entry).unwrap());
    }

    #[test]
    fn bare_package_specifiers_resolve_through_their_base_url() {
        let root = tempfile::tempdir().unwrap();
        let package = root.path().join("node_modules/dsh-tool-parity-probe");
        fs::create_dir_all(&package).unwrap();
        fs::write(
            package.join("package.json"),
            r#"{"name":"dsh-tool-parity-probe","type":"module","exports":{".":"./index.js"}}"#,
        )
        .unwrap();
        fs::write(
            package.join("index.js"),
            "export function apply() {}
",
        )
        .unwrap();
        assert_eq!(
            resolve_entry_file(
                "dsh-tool-parity-probe",
                Some(root.path().to_string_lossy().as_ref())
            ),
            Some(package.join("index.js"))
        );
    }

    #[test]
    fn recording_keys_are_stable_and_input_sensitive() {
        let root = tempfile::tempdir().unwrap();
        let entry = write_package(root.path());
        let content = package_content_hash(&entry).unwrap();
        let inputs = LazyRecordingKeyInputs::new(
            "row",
            entry.to_string_lossy().as_ref(),
            None,
            content,
            &json!({"a": 1}),
            "test-version".into(),
        );
        assert_eq!(inputs.key(), inputs.key());
        let mut changed = inputs.clone();
        changed.routing_scope = Some("7".into());
        assert_ne!(inputs.key(), changed.key());
    }

    #[test]
    fn valid_asleep_recordings_build_host_side_lazy_modules() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        let entry = write_package(root.path());
        let mut activation = activation(JsGuardVerdict {
            resident: false,
            violations: vec![],
        });
        activation.tool_captures.push(JsToolCapture {
            callback_id: "callback-1".to_owned(),
            routing_key: None,
            name: "fixture_tool".to_owned(),
            description: "Fixture".to_owned(),
            parameters: serde_json::Map::new(),
            output_schema: json!({"type":"object"}),
            timeout_ms: None,
            defer_loading: None,
            has_render: true,
            has_presentation_meta: false,
            answers: Vec::new(),
            has_when: false,
            guidance: None,
            root: false,
        });
        let recording = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
            &activation,
        )
        .unwrap();
        store.record(recording).unwrap();
        let module = recorded_lazy_module(
            &store,
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
        )
        .unwrap();
        assert_eq!(module.snapshot.tools.len(), 1);
        assert_eq!(module.snapshot.tools[0].name, "fixture_tool");
    }

    #[test]
    fn boot_snapshot_drops_lazy_modules_invalidated_after_the_scan() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        let entry = write_package(root.path());
        let activation = activation(JsGuardVerdict {
            resident: false,
            violations: vec![],
        });
        let recording = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
            &activation,
        )
        .unwrap();
        let inputs = recording.key_inputs.clone();
        store.record(recording).unwrap();
        let module = recorded_lazy_module(
            &store,
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
        )
        .unwrap();
        let snapshot = LazyBootSnapshot::new(store.clone());
        // A stale or incorrectly populated scan must not defer a third-party row,
        // even with a completely valid recording still present in the store.
        snapshot.insert(
            LazyDecisionLookup::new("row", "third-party", None, &json!({})),
            LazyBootDecision {
                decision: store.decide(&inputs),
                lazy_module: Some(module.clone()),
            },
        );
        assert!(snapshot.decision("row", "third-party", None, &json!({})).is_none());
        snapshot.insert(
            LazyDecisionLookup::new("row", &inputs.specifier, None, &json!({})),
            LazyBootDecision {
                decision: store.decide(&inputs),
                lazy_module: Some(module),
            },
        );
        assert!(
            snapshot
                .decision("row", &inputs.specifier, None, &json!({}))
                .and_then(|decision| decision.lazy_module)
                .is_some()
        );
        store.invalidate_late(
            &inputs.specifier,
            &inputs.package_content_hash,
            "ctx.fs.write",
        );
        assert!(
            snapshot
                .decision("row", &inputs.specifier, None, &json!({}))
                .and_then(|decision| decision.lazy_module)
                .is_none()
        );
    }

    #[test]
    fn prior_format_recordings_are_deleted_not_reused() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        let entry = write_package(root.path());
        let activation = activation(JsGuardVerdict {
            resident: false,
            violations: vec![],
        });
        let mut recording = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
            &activation,
        )
        .unwrap();
        recording.format_version = LAZY_RECORDING_FORMAT_VERSION - 1;
        recording.key_inputs.recording_format_version = LAZY_RECORDING_FORMAT_VERSION - 1;
        recording.key = recording.key_inputs.key();
        let path = store.root().join(format!("{}.json", recording.key));
        store.write(&recording).unwrap();
        assert!(store.read(&recording.key).is_none());
        assert!(!path.exists());
    }

    #[test]
    fn promoted_keys_keep_their_independent_store_version() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        fs::create_dir_all(store.root()).unwrap();
        let key = "b".repeat(64);
        fs::write(
            store.root().join(PROMOTED_FILE),
            format!("{{\"version\":2,\"keys\":[\"{key}\"]}}"),
        )
        .unwrap();
        let reloaded = LazyRecordingStore::new(root.path());
        assert!(reloaded.is_promoted(&key));
    }

    #[test]
    fn corrupted_recordings_are_deleted_not_fatal() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        fs::create_dir_all(store.root()).unwrap();
        let key = "a".repeat(64);
        let path = store.root().join(format!("{key}.json"));
        fs::write(&path, b"not json").unwrap();
        assert!(store.read(&key).is_none());
        assert!(!path.exists());
    }

    #[test]
    fn session_scoped_listener_violations_are_session_lazy_not_resident() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        let entry = write_package(root.path());
        let activation = activation(JsGuardVerdict {
            resident: true,
            violations: vec!["ctx.on:session/created".to_owned()],
        });
        let recording = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
            &activation,
        )
        .unwrap();
        let inputs = recording.key_inputs.clone();
        store.record(recording).unwrap();
        match store.decide(&inputs) {
            LazyDecision::SessionLazyCandidate { events, .. } => {
                assert_eq!(events, ["ctx.on:session/created"]);
            }
            decision => panic!("expected session-lazy candidate, got {decision:?}"),
        }
    }

    #[test]
    fn tool_execution_hooks_are_session_lazy_events() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        let entry = write_package(root.path());
        let activation = activation(JsGuardVerdict {
            resident: true,
            violations: vec![
                "ctx.on:agent/pre-step".to_owned(),
                "ctx.on:tools/post-execute".to_owned(),
            ],
        });
        let recording = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
            &activation,
        )
        .unwrap();
        let inputs = recording.key_inputs.clone();
        store.record(recording).unwrap();
        assert!(matches!(
            store.decide(&inputs),
            LazyDecision::SessionLazyCandidate { .. }
        ));
    }

    #[test]
    fn unknown_listener_events_stay_resident() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        let entry = write_package(root.path());
        let activation = activation(JsGuardVerdict {
            resident: true,
            violations: vec!["ctx.on:plugin/custom".to_owned()],
        });
        let recording = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
            &activation,
        )
        .unwrap();
        let inputs = recording.key_inputs.clone();
        store.record(recording).unwrap();
        assert!(matches!(
            store.decide(&inputs),
            LazyDecision::Resident { .. }
        ));
    }

    #[test]
    fn recordings_for_the_same_row_in_different_routing_scopes_coexist() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        let entry = write_package(root.path());
        for scope in ["4", "5"] {
            let activation = activation(JsGuardVerdict {
                resident: false,
                violations: Vec::new(),
            });
            let recording = recording_from_activation(
                "row",
                entry.to_string_lossy().as_ref(),
                Some(root.path().to_string_lossy().as_ref()),
                Some(scope.to_owned()),
                &json!({}),
                &activation,
            )
            .unwrap();
            store.record(recording).unwrap();
        }
        let entries = fs::read_dir(store.root()).unwrap().count();
        assert_eq!(entries, 2);
    }

    #[test]
    fn worker_capture_order_covers_kinds_without_callback_ids() {
        let mut activation = activation(JsGuardVerdict {
            resident: false,
            violations: vec![],
        });
        activation.capture_order = vec![
            JsCaptureOrderEntry {
                kind: "llmDirectory".into(),
                name: String::new(),
                sequence: 1,
            },
            JsCaptureOrderEntry {
                kind: "tool".into(),
                name: "fixture_tool".into(),
                sequence: 2,
            },
            JsCaptureOrderEntry {
                kind: "agentPreset".into(),
                name: "fixture-preset".into(),
                sequence: 3,
            },
        ];
        assert_eq!(
            registration_order(&activation),
            vec![
                LazyRegistrationOrderEntry {
                    kind: "llmDirectory".into(),
                    name: String::new(),
                    sequence: Some(1),
                },
                LazyRegistrationOrderEntry {
                    kind: "tool".into(),
                    name: "fixture_tool".into(),
                    sequence: Some(2),
                },
                LazyRegistrationOrderEntry {
                    kind: "agentPreset".into(),
                    name: "fixture-preset".into(),
                    sequence: Some(3),
                },
            ]
        );
    }

    #[test]
    fn promote_deletes_the_recording_and_keeps_the_key_resident() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        let entry = write_package(root.path());
        let mut activation = activation(JsGuardVerdict {
            resident: false,
            violations: vec![],
        });
        activation.tool_captures.push(JsToolCapture {
            callback_id: "tool-cb-1".into(),
            routing_key: None,
            name: "fixture_tool".into(),
            description: "fixture".into(),
            parameters: Default::default(),
            output_schema: Value::Null,
            timeout_ms: None,
            defer_loading: None,
            has_render: false,
            has_presentation_meta: false,
            answers: Vec::new(),
            has_when: false,
            guidance: None,
            root: false,
        });
        let recording = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
            &activation,
        )
        .unwrap();
        assert_eq!(
            recording.registration_order,
            vec![LazyRegistrationOrderEntry {
                kind: "tool".into(),
                name: "fixture_tool".into(),
                sequence: Some(1),
            }]
        );
        let inputs = recording.key_inputs.clone();
        let key = inputs.key();
        store.record(recording).unwrap();
        assert!(matches!(
            store.decide(&inputs),
            LazyDecision::AsleepCandidate { .. }
        ));
        store.promote(&key);
        assert!(matches!(
            store.decide(&inputs),
            LazyDecision::Resident { .. }
        ));
        assert!(!store.root().join(format!("{key}.json")).exists());
    }

    #[test]
    fn late_violations_delete_recordings_and_pin_plugin_content_resident() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        let entry = write_package(root.path());
        let activation = activation(JsGuardVerdict {
            resident: false,
            violations: vec![],
        });
        let recording = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
            &activation,
        )
        .unwrap();
        let inputs = recording.key_inputs.clone();
        let key = inputs.key();
        store.record(recording.clone()).unwrap();
        assert!(matches!(
            store.decide(&inputs),
            LazyDecision::AsleepCandidate { .. }
        ));

        store.invalidate_late(
            &inputs.specifier,
            &inputs.package_content_hash,
            "service:workspace.readFile",
        );

        assert!(!store.root().join(format!("{key}.json")).exists());
        match store.decide(&inputs) {
            LazyDecision::Resident { reasons, .. } => {
                assert_eq!(reasons, ["lateViolation:service:workspace.readFile"]);
            }
            decision => panic!("expected late-violation resident decision, got {decision:?}"),
        }
        store.record(recording).unwrap();
        assert!(!store.root().join(format!("{key}.json")).exists());

        let changed = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({"changed": true}),
            &activation,
        )
        .unwrap();
        assert_ne!(changed.key, key);
        assert!(matches!(
            store.decide(&changed.key_inputs),
            LazyDecision::Resident { .. }
        ));

        let reloaded = LazyRecordingStore::new(root.path());
        assert!(matches!(
            reloaded.decide(&changed.key_inputs),
            LazyDecision::Resident { .. }
        ));

        fs::write(
            &entry,
            "export function apply() { globalThis.fixture = true }",
        )
        .unwrap();
        let fixed = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
            &activation,
        )
        .unwrap();
        assert_ne!(
            fixed.key_inputs.package_content_hash,
            inputs.package_content_hash
        );
        assert!(matches!(
            store.decide(&fixed.key_inputs),
            LazyDecision::NoRecording
        ));
        store.record(fixed.clone()).unwrap();
        assert!(matches!(
            store.decide(&fixed.key_inputs),
            LazyDecision::AsleepCandidate { .. }
        ));
    }

    #[test]
    fn late_violations_apply_across_routing_scopes() {
        let root = tempfile::tempdir().unwrap();
        let store = LazyRecordingStore::new(root.path());
        let entry = write_package(root.path());
        let activation = activation(JsGuardVerdict {
            resident: false,
            violations: vec![],
        });
        let unscoped = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            None,
            &json!({}),
            &activation,
        )
        .unwrap();
        let scoped = recording_from_activation(
            "row",
            entry.to_string_lossy().as_ref(),
            Some(root.path().to_string_lossy().as_ref()),
            Some("preset:scoped".to_owned()),
            &json!({}),
            &activation,
        )
        .unwrap();
        store.record(unscoped.clone()).unwrap();
        store.record(scoped.clone()).unwrap();

        store.invalidate_late(
            &scoped.key_inputs.specifier,
            &scoped.key_inputs.package_content_hash,
            "effect:timer",
        );

        assert!(matches!(
            store.decide(&scoped.key_inputs),
            LazyDecision::Resident { .. }
        ));
        assert!(matches!(
            store.decide(&unscoped.key_inputs),
            LazyDecision::Resident { .. }
        ));
    }
}
