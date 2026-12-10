//! Entry resolution and service-driven activation on the canonical Rust Cordis runtime.

use dsh_cordis::{
    Context, Plugin, Runtime,
    js_bridge::{
        EvalScope, JsBridge, JsBridgePlugin, JsBridgeProvider, JsCompatFacade, JsPluginMetadata,
        JsPluginSpec,
    },
};
use dsh_prelude::{
    anyhow::{Result, anyhow, bail, ensure},
    async_trait,
    serde_json::{Value, json},
    tokio::sync::Mutex,
    tracing,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{
        Arc, OnceLock, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};

static NEXT_REALM_NAMESPACE: AtomicU64 = AtomicU64::new(1);

/// Native plugin mounted inside an isolating group. Native plugins publish
/// plain service names; this wrapper re-publishes each isolated name under its
/// realm key so consumers that resolve through the same scope find it.
struct IsolatedNative {
    inner: Arc<dyn Plugin>,
    scope: EvalScope,
}

#[async_trait]
impl Plugin for IsolatedNative {
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    fn display_name(&self) -> std::borrow::Cow<'_, str> {
        self.inner.display_name()
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        self.inner.apply(ctx).await?;
        for (name, _) in &self.scope.isolation_realms {
            let isolated = self.scope.service_key(name).into_owned();
            let provided = ctx
                .erased_service_snapshot()
                .into_iter()
                .find(|(key, _)| key.as_ref() == name.as_str())
                .map(|(_, value)| value);
            if let Some(value) = provided
                && !ctx.has(&isolated)
            {
                ctx.provide_erased(std::borrow::Cow::Owned(isolated), value)?;
            }
        }
        Ok(())
    }
}

pub trait NativeFactory: Send + Sync {
    fn required_services(&self) -> &[String];
    /// Declarative containers can defer interpolation to their child activations.
    fn defers_config_interpolation(&self) -> bool {
        false
    }
    fn requires_settled_host(&self) -> bool {
        false
    }
    fn supports_live_config(&self) -> bool {
        false
    }
    fn create(&self, config: Value) -> Result<Arc<dyn Plugin>>;
}

/// Authorization and resolution of an explicitly supported legacy JS specifier.
/// The resolver supplies a package-specific base when needed.
pub trait LegacyResolver: Send + Sync {
    fn resolve(&self, id: &str, name: &str) -> Result<Option<LegacyModule>>;
}

#[derive(Debug, Clone)]
pub struct LegacyModule {
    pub specifier: String,
    pub base_url: Option<String>,
}

#[derive(Clone, Default)]
pub struct Registry {
    native: HashMap<String, Arc<dyn NativeFactory>>,
    legacy: Option<Arc<dyn LegacyResolver>>,
}

impl Registry {
    pub fn register(
        &mut self,
        name: impl Into<String>,
        factory: Arc<dyn NativeFactory>,
    ) -> Result<()> {
        let name = name.into();
        use std::collections::hash_map::Entry;
        match self.native.entry(name) {
            Entry::Vacant(slot) => {
                slot.insert(factory);
                Ok(())
            }
            Entry::Occupied(slot) => bail!("native plugin {} is already registered", slot.key()),
        }
    }

    pub fn set_legacy_resolver(&mut self, resolver: Arc<dyn LegacyResolver>) {
        self.legacy = Some(resolver);
    }

    /// Provide a shipped factory while retaining a factory explicitly installed by the launcher.
    pub fn register_default(&mut self, name: impl Into<String>, factory: Arc<dyn NativeFactory>) {
        self.native.entry(name.into()).or_insert(factory);
    }

    pub fn has_native(&self, name: &str) -> bool {
        self.native.contains_key(name)
    }

    /// Number of registered native factories. This is inventory metadata only;
    /// factories themselves remain owned by this registry.
    pub fn native_factory_count(&self) -> usize {
        self.native.len()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    pub id: String,
    pub name: String,
    pub message: String,
}

fn oracle_error_text(message: &str) -> String {
    if let Some((_, detail)) = message.rsplit_once("failed during apply: ") {
        return format!("Error: {detail}");
    }
    if message.starts_with("Error: ") {
        return message.to_owned();
    }
    format!("Error: {message}")
}

fn inventory_failure_diagnostic(message: &str) -> String {
    oracle_error_text(message)
        .strip_prefix("Error: ")
        .expect("oracle error text prefix")
        .to_owned()
}

/// Render one inactive row as the oracle's reload diagnostic renders it: no
/// stack frames, pending services distinct from activation failures.
pub fn inactive_diagnostic_line(diagnostic: &Diagnostic) -> String {
    let detail = if let Some(missing) = diagnostic.message.strip_prefix("missing required services")
    {
        let missing = missing.strip_prefix(':').unwrap_or(missing).trim();
        let count = if missing.is_empty() {
            0
        } else {
            missing.split(',').count()
        };
        let noun = if count == 1 { "service" } else { "services" };
        let missing = if missing.is_empty() {
            "unknown"
        } else {
            missing
        };
        format!("pending (waiting for {noun}: {missing})")
    } else {
        oracle_error_text(&diagnostic.message)
    };
    format!("{} ({}): {detail}", diagnostic.id, diagnostic.name)
}

/// Render the oracle app-boot activation warning thrown for newly inactive rows.
pub fn activation_diagnostic(bin_name: &str, failures: &[Diagnostic]) -> String {
    let noun = if failures.len() == 1 {
        "entry"
    } else {
        "entries"
    };
    let lines = failures
        .iter()
        .map(inactive_diagnostic_line)
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "{bin_name}: warning: {} {noun} did not activate\n{lines}",
        failures.len()
    )
}

#[derive(Debug)]
pub struct StartupError(pub Vec<Diagnostic>);

impl std::fmt::Display for StartupError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "required profile entries failed")?;
        for issue in &self.0 {
            write!(out, " [{}: {}]", issue.id, issue.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for StartupError {}

#[derive(Debug, Clone, Eq, PartialEq)]
pub enum ActivationKind {
    Native,
    Group,
    Legacy {
        specifier: String,
        base_url: Option<String>,
    },
}

/// One successfully mounted composition row. The vec is bounded by the
/// composed profile entry count and is disposed with `Booted`.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct ActivationRecord {
    pub id: String,
    pub name: String,
    pub kind: ActivationKind,
}

pub struct Booted {
    pub runtime: Runtime,
    /// Adds and removes rows after activation (oracle Loader entry updates).
    pub live: LiveLoader,
    pub active: Vec<String>,
    pub activations: Vec<ActivationRecord>,
    pub warnings: Vec<Diagnostic>,
}

/// Serializable activation snapshot for one composed loader row.
///
/// This is the native service surface behind the oracle's `loader` key. The
/// loader owns this state directly, so `fiberLive` changes with activation
/// rather than being a static copy of the profile composition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderEntryPending {
    /// Injection keys the pending fiber declared, in declaration order.
    pub inject: Vec<String>,
    /// Injection keys currently absent from the fiber context.
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderEntrySnapshot {
    /// Qualified loader id; nested rows use the oracle `parent:child` form.
    pub id: String,
    /// Tree-local id addressed by profile patches.
    pub patch_id: String,
    pub name: String,
    pub is_tree: bool,
    pub fiber_live: bool,
    pub disabled: bool,
    pub failure_diagnostic: Option<String>,
    pub pending: Option<LoaderEntryPending>,
}

/// Live loader service published under the oracle `loader` key.
///
/// Cloning is cheap and shares the same bounded entry table. The table is
/// replaced wholesale when activation starts and individual rows are updated
/// as their fibers mount or are disabled.
#[derive(Clone, Default)]
pub struct LoaderService {
    entries: Arc<RwLock<Vec<LoaderEntrySnapshot>>>,
    live_native: Arc<RwLock<BTreeMap<String, Arc<LiveNativeEntry>>>>,
}

impl LoaderService {
    fn install(entries: Vec<LoaderEntrySnapshot>) -> Self {
        Self {
            entries: Arc::new(RwLock::new(entries)),
            ..Self::default()
        }
    }

    pub fn entries(&self) -> Vec<LoaderEntrySnapshot> {
        self.entries
            .read()
            .expect("loader entries poisoned")
            .clone()
    }

    pub fn live_native_entry(&self, id: &str) -> Option<Arc<LiveNativeEntry>> {
        self.live_native
            .read()
            .expect("live loader entries poisoned")
            .get(id)
            .cloned()
    }

    fn update(&self, id: &str, update: impl FnOnce(&mut LoaderEntrySnapshot)) {
        if let Some(entry) = self
            .entries
            .write()
            .expect("loader entries poisoned")
            .iter_mut()
            .find(|entry| entry.patch_id == id)
        {
            update(entry);
        }
    }

    pub fn mark_fiber_live(&self, id: &str) {
        self.update(id, |entry| {
            entry.fiber_live = true;
            entry.failure_diagnostic = None;
            entry.pending = None;
        });
    }

    pub fn mark_failure(&self, id: &str, message: &str) {
        self.update(id, |entry| {
            entry.fiber_live = false;
            entry.failure_diagnostic = Some(inventory_failure_diagnostic(message));
            entry.pending = None;
        });
    }

    pub fn mark_disabled(&self, id: &str) {
        self.update(id, |entry| {
            entry.disabled = true;
            entry.failure_diagnostic = None;
            entry.pending = None;
        });
    }

    pub fn mark_pending(&self, id: &str, inject: Vec<String>, missing: Vec<String>) {
        self.update(id, |entry| {
            entry.fiber_live = false;
            entry.failure_diagnostic = None;
            entry.pending = Some(LoaderEntryPending { inject, missing });
        });
    }

    fn remove(&self, id: &str) {
        self.entries
            .write()
            .expect("loader entries poisoned")
            .retain(|entry| entry.patch_id != id);
    }

    fn upsert(&self, snapshot: LoaderEntrySnapshot) {
        let mut entries = self.entries.write().expect("loader entries poisoned");
        match entries
            .iter_mut()
            .find(|entry| entry.patch_id == snapshot.patch_id)
        {
            Some(entry) => *entry = snapshot,
            None => entries.push(snapshot),
        }
    }
}

#[derive(Clone)]
pub struct LiveNativeConfig {
    pub revision: u64,
    pub raw: Value,
    pub effective: Value,
}

pub struct LiveNativeEntry {
    name: String,
    factory: Arc<dyn NativeFactory>,
    facade: Arc<JsCompatFacade>,
    scope: EvalScope,
    activation: Mutex<Option<(Context, Runtime)>>,
    config: RwLock<Option<LiveNativeConfig>>,
}

impl LiveNativeEntry {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn config(&self) -> Option<LiveNativeConfig> {
        self.config.read().expect("live config poisoned").clone()
    }

    async fn prepare(&self, raw: &Value) -> Result<(Value, Arc<dyn Plugin>)> {
        let effective = if self.factory.defers_config_interpolation() {
            raw.clone()
        } else {
            self.facade.interpolate_value(raw, &self.scope).await?
        };
        let plugin = self.factory.create(effective.clone())?;
        Ok((effective, plugin))
    }

    pub async fn validate(&self, revision: u64, raw: &Value) -> Result<()> {
        let _activation = self.activation.lock().await;
        ensure!(
            self.config()
                .is_some_and(|config| config.revision == revision),
            "configuration entry changed"
        );
        self.prepare(raw).await?;
        Ok(())
    }

    pub async fn replace(&self, raw: Value) -> Result<()> {
        let mut activation = self.activation.lock().await;
        let current = self
            .config()
            .ok_or_else(|| anyhow!("configuration entry is inactive"))?;
        if current.raw == raw {
            return Ok(());
        }
        let (effective, next_plugin) = self.prepare(&raw).await?;
        let previous_plugin = self.factory.create(current.effective.clone())?;
        let (parent, runtime) = activation
            .take()
            .ok_or_else(|| anyhow!("configuration entry is inactive"))?;
        runtime.shutdown().await;
        let mut next = parent.child_runtime();
        if let Err(error) = next.mount(next_plugin.as_ref()).await {
            return match next.mount(previous_plugin.as_ref()).await {
                Ok(()) => {
                    *activation = Some((parent, next));
                    Err(error)
                }
                Err(rollback) => {
                    *self.config.write().expect("live config poisoned") = None;
                    Err(anyhow!(
                        "replacement failed: {error:#}; rollback failed: {rollback:#}"
                    ))
                }
            };
        }
        *activation = Some((parent, next));
        *self.config.write().expect("live config poisoned") = Some(LiveNativeConfig {
            revision: current.revision + 1,
            raw,
            effective,
        });
        Ok(())
    }
}

struct LiveNativeMount {
    id: String,
    entry: Arc<LiveNativeEntry>,
    raw: Value,
    loader: LoaderService,
}

#[async_trait]
impl Plugin for LiveNativeMount {
    fn name(&self) -> &'static str {
        "live-native-entry"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let (effective, plugin) = self.entry.prepare(&self.raw).await?;
        let mut runtime = ctx.child_runtime();
        runtime.mount(plugin.as_ref()).await?;
        *self.entry.activation.lock().await = Some((ctx.clone(), runtime));
        *self.entry.config.write().expect("live config poisoned") = Some(LiveNativeConfig {
            revision: 1,
            raw: self.raw.clone(),
            effective,
        });
        let loader = self.loader.clone();
        let id = self.id.clone();
        let entry = self.entry.clone();
        ctx.effect(move || async move {
            loader
                .live_native
                .write()
                .expect("live loader entries poisoned")
                .remove(&id);
            let mut activation = entry.activation.lock().await;
            *entry.config.write().expect("live config poisoned") = None;
            if let Some((_, runtime)) = activation.take() {
                runtime.shutdown().await;
            }
        })?;
        self.loader
            .live_native
            .write()
            .expect("live loader entries poisoned")
            .insert(self.id.clone(), self.entry.clone());
        Ok(())
    }
}

struct LoaderServiceProvider {
    service: LoaderService,
    settled: dsh_cordis::HostSettled,
}

#[async_trait]
impl Plugin for LoaderServiceProvider {
    fn name(&self) -> &'static str {
        "loader"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide("loader", Arc::new(self.service.clone()))?;
        ctx.provide(
            dsh_cordis::HOST_SETTLED_SERVICE_KEY,
            Arc::new(self.settled.clone()),
        )?;
        Ok(())
    }
}

/// Raw entry configs keyed by patch id, collected once per boot so the
/// per-row loader scope can ship each config exactly once instead of
/// repeating it in every row's visible-entry list. Only entries that
/// declared a config key appear; the oracle keeps `options.config` absent
/// otherwise. `!!js` subtrees stay as `{__jsExpr}` objects for worker-side
/// evaluation, exactly as the oracle evaluates them against the fiber.
fn collect_loader_configs(rows: &[Row]) -> HashMap<String, Value> {
    fn visit(row: &Row, out: &mut HashMap<String, Value>) {
        if row.has_config {
            out.insert(row.id.clone(), row.config.clone());
        }
        if let Some(children) = &row.children {
            for child in children {
                visit(child, out);
            }
        }
    }
    let mut out = HashMap::new();
    for row in rows {
        visit(row, &mut out);
    }
    out
}

/// Host-service owner answering the worker's one-shot pull for every
/// entry's raw composed config. Shipping the map once per worker avoids
/// repeating it in each row's activation scope — the per-row entries list
/// stays facts-only exactly as before.
struct LoaderEntryConfigsHandler {
    configs: HashMap<String, Value>,
}

#[async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for LoaderEntryConfigsHandler {
    async fn call(&self, service: &str, _params: Value) -> Result<Option<Value>, String> {
        if service != "loader/entryConfigs" {
            return Ok(None);
        }
        let map = json!(self.configs);
        Ok(Some(map))
    }
}

fn flatten_loader_entries(rows: &[Row]) -> Vec<LoaderEntrySnapshot> {
    fn visit(row: &Row, parent: Option<&str>, entries: &mut Vec<LoaderEntrySnapshot>) {
        let id = parent.map_or_else(|| row.id.clone(), |parent| format!("{parent}:{}", row.id));
        entries.push(LoaderEntrySnapshot {
            id: id.clone(),
            patch_id: row.id.clone(),
            name: row.name.clone(),
            is_tree: row.children.is_some(),
            fiber_live: false,
            disabled: false,
            failure_diagnostic: None,
            pending: None,
        });
        if let Some(children) = &row.children {
            for child in children {
                visit(child, Some(&id), entries);
            }
        }
    }
    let mut entries = Vec::new();
    for row in rows {
        visit(row, None, &mut entries);
    }
    entries
}

struct ScopeReader(OnceLock<Context>);

#[async_trait]
impl Plugin for ScopeReader {
    fn name(&self) -> &'static str {
        "cordis-loader-scope"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        self.0
            .set(ctx.clone())
            .map_err(|_| anyhow!("loader scope already mounted"))
    }
}

#[derive(Debug)]
struct Row {
    id: String,
    name: String,
    disabled: Option<Value>,
    config: Value,
    /// Whether the composed entry declared a config key at all; the oracle
    /// keeps `options.config` absent for undeclared entries rather than
    /// shipping an empty object.
    has_config: bool,
    inject: Vec<String>,
    realms: BTreeMap<String, String>,
    children: Option<Vec<Row>>,
}

impl Row {
    fn parse(value: Value, namespace: u64, inherited: &BTreeMap<String, String>) -> Result<Self> {
        let issues = dsh_cordis::js_bridge::validate_entry_options(&value, false);
        if let Some(issue) = issues.first() {
            bail!(
                "invalid loader entry {:?} {}: {}",
                value["id"],
                issue.path.join("."),
                issue.message
            );
        }
        let id = value["id"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("loader entry requires id after composition"))?
            .to_owned();
        let name = value["name"].as_str().expect("validated name").to_owned();
        let mut realms = inherited.clone();
        for realm in super::resolve_isolate_realms(&id, value.get("isolate")) {
            let label = if realm.suffix.starts_with('#') {
                format!("{namespace}{}", realm.suffix)
            } else {
                realm.suffix
            };
            realms.insert(realm.service, label);
        }
        let inject = match &value["inject"] {
            Value::Array(names) => names
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            // Oracle `Inject.resolve` treats every object key as a required
            // service; the value is intercept metadata, not enablement.
            Value::Object(names) => names.keys().map(|name| name.to_owned()).collect(),
            _ => Vec::new(),
        };
        let children = if value["group"] == true {
            let rows = value["config"].as_array().expect("validated group config");
            Some(
                rows.iter()
                    .cloned()
                    .map(|row| Self::parse(row, namespace, &realms))
                    .collect::<Result<_>>()?,
            )
        } else {
            None
        };
        Ok(Self {
            id,
            name,
            disabled: value.get("disabled").cloned(),
            config: value.get("config").cloned().unwrap_or_else(|| json!({})),
            has_config: value.get("config").is_some(),
            inject,
            realms,
            children,
        })
    }

    fn diagnostic(&self, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            id: self.id.clone(),
            name: self.name.clone(),
            message: message.into(),
        }
    }

    fn validate_ids(&self, ids: &mut HashSet<String>) -> Result<()> {
        ensure!(
            ids.insert(self.id.clone()),
            "duplicate loader entry id {:?}",
            self.id
        );
        if let Some(children) = &self.children {
            for child in children {
                child.validate_ids(ids)?;
            }
        }
        Ok(())
    }
}

enum Resolved {
    Native(Arc<dyn NativeFactory>),
    /// The flag marks a module proven inert, mounted without importing it.
    Legacy(LegacyModule, JsPluginMetadata, bool, Option<dsh_cordis::js_bridge::JsLazyModule>),
    Group,
}

impl Resolved {
    fn services(&self) -> &[String] {
        match self {
            Self::Native(factory) => factory.required_services(),
            Self::Legacy(_, metadata, ..) => &metadata.declared_inject,
            Self::Group => &[],
        }
    }
}

fn loader_entry_json(entry: &LoaderEntrySnapshot) -> Value {
    json!({
        "id": entry.id,
        "patchId": entry.patch_id,
        "name": entry.name,
        "isTree": entry.is_tree,
        "fiberLive": entry.fiber_live,
        "fiberState": if entry.fiber_live {
            "active"
        } else if entry.failure_diagnostic.is_some() {
            "failed"
        } else if entry.pending.is_some() {
            "pending"
        } else {
            "none"
        },
        "disabled": entry.disabled,
        "inject": entry.pending.as_ref().map(|pending| pending.inject.clone()).unwrap_or_default(),
        "missing": entry.pending.as_ref().map(|pending| pending.missing.clone()).unwrap_or_default(),
    })
}

fn loader_entries_json<'a>(entries: impl Iterator<Item = &'a LoaderEntrySnapshot>) -> Value {
    json!({
        "entries": entries.map(loader_entry_json).collect::<Vec<_>>(),
    })
}

async fn push_loader_entry_state(
    bridge: &dyn JsBridge,
    loader_service: &LoaderService,
    patch_id: &str,
) {
    let Some(entry) = loader_service
        .entries()
        .into_iter()
        .find(|entry| entry.patch_id == patch_id)
    else {
        return;
    };
    bridge
        .push_event("loader/entry", loader_entry_json(&entry))
        .await;
}

fn merged_inject(row: &Row, resolved: &Resolved) -> Vec<String> {
    let mut inject = row.inject.clone();
    for service in resolved.services() {
        if !inject.contains(service) {
            inject.push(service.clone());
        }
    }
    inject
}

struct Pending {
    row: Row,
    resolved: Option<Resolved>,
    /// The entry's creation-time disabled decision. Cordis evaluates this
    /// while creating the entry, not reactively whenever a service changes.
    disabled: Option<bool>,
}

impl From<Row> for Pending {
    fn from(row: Row) -> Self {
        Self {
            row,
            resolved: None,
            disabled: None,
        }
    }
}

async fn resolve(row: &Row, registry: &Registry, bridge: &dyn JsBridge) -> Result<Resolved> {
    if row.children.is_some() {
        return Ok(Resolved::Group);
    }
    if let Some(factory) = registry.native.get(&row.name) {
        return Ok(Resolved::Native(factory.clone()));
    }
    let module = match &registry.legacy {
        Some(resolver) => resolver.resolve(&row.id, &row.name)?,
        None => None,
    }
    .ok_or_else(|| anyhow!("no native or admitted legacy plugin for {:?}", row.name))?;
    if let Some(metadata) = bridge
        .inert_module(&module.specifier, module.base_url.as_deref())
        .await
    {
        tracing::info!(row = %row.id, specifier = %module.specifier, "row mounted without importing its module: proven inert");
        return Ok(Resolved::Legacy(module, metadata, true, None));
    }
    if let Some(lazy) = bridge
        .lazy_module(&row.id, &module.specifier, module.base_url.as_deref(), &row.config)
        .await
    {
        let metadata = JsPluginMetadata {
            specifier: module.specifier.clone(),
            resolved_name: lazy.snapshot.resolved_name.clone(),
            declared_inject: lazy.snapshot.declared_inject.clone(),
            has_default_export: false,
        };
        return Ok(Resolved::Legacy(module, metadata, false, Some(lazy)));
    }
    let metadata = bridge
        .inspect_plugin(&module.specifier, module.base_url.as_deref())
        .await?;
    Ok(Resolved::Legacy(module, metadata, false, None))
}

/// One row's own activation group, so the row can be disposed without its
/// siblings (oracle: each Loader entry owns a fiber).
async fn mount_row(
    row: &Row,
    resolved: Resolved,
    scope: EvalScope,
    context: &Context,
    facade: &Arc<JsCompatFacade>,
    loader_service: &LoaderService,
) -> (Result<Runtime>, ActivationKind) {
    let mut runtime = context.child_runtime();
    let (result, kind) = match resolved {
        Resolved::Group => unreachable!("groups expand into their rows"),
        Resolved::Native(factory) if factory.supports_live_config() => {
            let mount = LiveNativeMount {
                id: row.id.clone(),
                entry: Arc::new(LiveNativeEntry {
                    name: row.name.clone(),
                    factory,
                    facade: facade.clone(),
                    scope,
                    activation: Mutex::new(None),
                    config: RwLock::new(None),
                }),
                raw: row.config.clone(),
                loader: loader_service.clone(),
            };
            (runtime.mount(&mount).await, ActivationKind::Native)
        }
        Resolved::Native(factory) => {
            let config = if factory.defers_config_interpolation() {
                Ok(row.config.clone())
            } else {
                facade.interpolate_value(&row.config, &scope).await
            };
            let result = match config
                .map_err(Into::into)
                .and_then(|config| factory.create(config))
            {
                Ok(plugin) if scope.isolation_realms.is_empty() => {
                    runtime.mount(plugin.as_ref()).await
                }
                Ok(plugin) => {
                    runtime
                        .mount(&IsolatedNative {
                            inner: plugin,
                            scope: scope.clone(),
                        })
                        .await
                }
                Err(error) => Err(error.into()),
            };
            (result, ActivationKind::Native)
        }
        Resolved::Legacy(module, metadata, inert, lazy) => {
            let specifier = module.specifier.clone();
            let base_url = module.base_url.clone();
            let mut spec = JsPluginSpec::new(&row.id, module.specifier)
                .with_config(row.config.clone())
                .with_inject(row.inject.clone());
            spec.base_url = module.base_url;
            (
                runtime
                    .mount(
                        &JsBridgePlugin::new(spec)
                            .with_scope(scope)
                            .with_metadata(metadata)
                            .with_inert(inert)
                            .with_lazy(lazy),
                    )
                    .await,
                ActivationKind::Legacy {
                    specifier,
                    base_url,
                },
            )
        }
    };
    (result.map(|()| runtime), kind)
}

/// The activation groups of the mounted rows, newest last. The bound is the
/// composed row count plus rows added live.
#[derive(Clone, Default)]
pub struct LiveRows(
    Arc<std::sync::Mutex<Vec<LiveRow>>>,
    /// Rows already reported as not mounted, keyed by id, with the entry
    /// fields they were tried with and whether their apply failed. A later
    /// reconcile retries an apply failure only after its fields change and
    /// reports a missing service only once per fields.
    Arc<std::sync::Mutex<HashMap<String, (Value, bool)>>>,
);

/// One mounted row: its activation group, the entry fields it was mounted
/// from, and the service keys it consumes.
struct LiveRow {
    id: String,
    runtime: Runtime,
    mounted_from: Value,
    needs: Vec<String>,
}

impl Row {
    /// Entry fields whose change requires remounting the row.
    fn mounted_from(&self) -> Value {
        json!({ "name": self.name, "config": self.config, "inject": self.inject })
    }

    fn needs(&self, resolved: &Resolved, scope: &EvalScope) -> Vec<String> {
        self.inject
            .iter()
            .chain(resolved.services())
            .map(|service| scope.service_key(service).into_owned())
            .collect()
    }
}

impl LiveRows {
    fn insert(&self, row: &Row, runtime: Runtime, needs: Vec<String>) {
        self.1.lock().expect("live rows poisoned").remove(&row.id);
        self.0.lock().expect("live rows poisoned").push(LiveRow {
            id: row.id.clone(),
            runtime,
            mounted_from: row.mounted_from(),
            needs,
        });
    }

    fn note_failure(&self, row: &Row, apply_failed: bool) {
        self.1
            .lock()
            .expect("live rows poisoned")
            .insert(row.id.clone(), (row.mounted_from(), apply_failed));
    }

    /// `Some(apply_failed)` when this row was reported with the same fields.
    fn reported(&self, row: &Row) -> Option<bool> {
        let notes = self.1.lock().expect("live rows poisoned");
        notes
            .get(&row.id)
            .filter(|(fields, _)| *fields == row.mounted_from())
            .map(|(_, apply_failed)| *apply_failed)
    }

    fn mounted_from(&self, id: &str) -> Option<Value> {
        let rows = self.0.lock().expect("live rows poisoned");
        rows.iter().find(|row| row.id == id).map(|row| row.mounted_from.clone())
    }

    /// Newest-first ids of running rows that consume a service key the realm
    /// no longer provides.
    fn orphaned(&self, context: &Context) -> Vec<String> {
        let rows = self.0.lock().expect("live rows poisoned");
        rows.iter()
            .rev()
            .filter(|row| row.needs.iter().any(|key| !context.has(key)))
            .map(|row| row.id.clone())
            .collect()
    }

    /// Ids of the rows with a running activation group.
    pub fn ids(&self) -> Vec<String> {
        let rows = self.0.lock().expect("live rows poisoned");
        rows.iter().map(|row| row.id.clone()).collect()
    }

    /// Dispose one row's activation group; `false` when none runs.
    pub async fn dispose(&self, id: &str) -> bool {
        let taken = {
            let mut rows = self.0.lock().expect("live rows poisoned");
            rows.iter()
                .rposition(|row| row.id == id)
                .map(|index| rows.remove(index).runtime)
        };
        match taken {
            Some(runtime) => {
                runtime.shutdown().await;
                true
            }
            None => false,
        }
    }

    async fn dispose_all(&self) {
        loop {
            let next = self.0.lock().expect("live rows poisoned").pop();
            match next {
                Some(row) => row.runtime.shutdown().await,
                None => break,
            }
        }
    }
}

/// Mounted after the providers, so runtime shutdown disposes every row,
/// newest first, while the providers they consume still run.
struct RowsHost(LiveRows);

#[async_trait]
impl Plugin for RowsHost {
    fn name(&self) -> &'static str {
        "cordis-loader-rows"
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        let rows = self.0.clone();
        ctx.effect(move || async move { rows.dispose_all().await })?;
        Ok(())
    }
}

/// Service key of the [`LiveLoader`] a booted realm publishes.
pub const LIVE_LOADER_SERVICE_KEY: &str = "cordis.liveLoader";

/// What one [`LiveLoader::reconcile`] changed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LiveChange {
    /// Rows mounted by this call.
    pub added: Vec<String>,
    /// Rows whose activation group this call disposed.
    pub removed: Vec<String>,
    /// Rows disposed because their entry fields changed; they remount in
    /// `added` unless a warning names them.
    pub reloaded: Vec<String>,
    /// Rows disposed because a service they consume stopped; they remount in
    /// `added` once a provider runs again.
    pub stopped: Vec<String>,
    /// Rows that could not be mounted, with the reason.
    pub warnings: Vec<Diagnostic>,
}

/// Runtime entry updates of a booted realm (oracle `Group.update` on the root
/// Include): rows the composition no longer lists, or now disables, are
/// disposed; listed enabled rows without an activation group are resolved
/// and mounted. Rows already running keep their activation.
#[derive(Clone)]
pub struct LiveLoader {
    rows: LiveRows,
    registry: Registry,
    bridge: Arc<dyn JsBridge>,
    facade: Arc<JsCompatFacade>,
    base_scope: EvalScope,
    context: Context,
    loader: LoaderService,
    namespace: u64,
}

impl LiveLoader {
    /// Ids of the rows with a running activation group.
    pub fn running(&self) -> Vec<String> {
        self.rows.ids()
    }

    /// Apply the complete composed entry list.
    ///
    /// @param entries The composed profile rows, as activation received them.
    /// @returns The rows added and removed, and those that failed to mount.
    pub async fn reconcile(&self, entries: Vec<Value>) -> Result<LiveChange> {
        let rows: Vec<Row> = entries
            .into_iter()
            .map(|value| Row::parse(value, self.namespace, &self.base_scope.isolation_realms))
            .collect::<Result<_>>()?;
        let mut ids = HashSet::new();
        for row in &rows {
            row.validate_ids(&mut ids)?;
        }
        let mut leaves = Vec::new();
        let mut stack: Vec<Row> = rows.into_iter().rev().collect();
        while let Some(mut row) = stack.pop() {
            match row.children.take() {
                Some(children) => stack.extend(children.into_iter().rev()),
                None => leaves.push(row),
            }
        }
        let mut change = LiveChange::default();
        let mut wanted = Vec::new();
        for row in leaves {
            let mut scope = self.base_scope.clone();
            scope.merge_context(&self.context);
            scope.isolation_realms.clone_from(&row.realms);
            match self.facade.resolve_disabled(row.disabled.as_ref(), &scope).await {
                Ok(true) => {}
                Ok(false) => wanted.push((row, scope)),
                Err(error) => change.warnings.push(row.diagnostic(error.to_string())),
            }
        }
        let wanted_ids: HashSet<String> = wanted.iter().map(|(row, _)| row.id.clone()).collect();
        // A running row whose entry fields changed is remounted.
        let changed: HashSet<String> = wanted
            .iter()
            .filter(|(row, _)| {
                self.rows
                    .mounted_from(&row.id)
                    .is_some_and(|mounted| mounted != row.mounted_from())
            })
            .map(|(row, _)| row.id.clone())
            .collect();
        // Consumers stop before the providers they read, newest first.
        for id in self.rows.ids().into_iter().rev() {
            let dropped = !wanted_ids.contains(&id);
            if (dropped || changed.contains(&id)) && self.rows.dispose(&id).await {
                if dropped {
                    self.loader.remove(&id);
                    change.removed.push(id);
                } else {
                    self.loader.update(&id, |entry| {
                        entry.fiber_live = false;
                        entry.disabled = false;
                        entry.failure_diagnostic = None;
                        entry.pending = None;
                    });
                    change.reloaded.push(id);
                }
            }
        }
        // Rows consuming a service that stopped are disposed with it; they
        // remount below once a provider returns.
        loop {
            let orphaned = self.rows.orphaned(&self.context);
            if orphaned.is_empty() {
                break;
            }
            for id in orphaned {
                if self.rows.dispose(&id).await {
                    self.loader.update(&id, |entry| {
                        entry.fiber_live = false;
                        entry.failure_diagnostic = None;
                        entry.pending = None;
                    });
                    change.stopped.push(id);
                }
            }
        }
        let running: HashSet<String> = self.rows.ids().into_iter().collect();
        let mut pending: Vec<(Row, EvalScope)> = wanted
            .into_iter()
            .filter(|(row, _)| !running.contains(&row.id) && self.rows.reported(row) != Some(true))
            .collect();
        // A row waits for the services an earlier row of this call provides.
        loop {
            let mut progress = false;
            let mut waiting = Vec::new();
            for (row, scope) in pending {
                let resolve_started = std::time::Instant::now();
                let resolved = match resolve(&row, &self.registry, self.bridge.as_ref()).await {
                    Ok(resolved) => resolved,
                    Err(error) => {
                        self.loader.upsert(LoaderEntrySnapshot {
                            id: row.id.clone(),
                            patch_id: row.id.clone(),
                            name: row.name.clone(),
                            is_tree: false,
                            fiber_live: false,
                            disabled: false,
                            failure_diagnostic: Some(inventory_failure_diagnostic(&format!(
                                "{error:#}"
                            ))),
                            pending: None,
                        });
                        change.warnings.push(row.diagnostic(format!("{error:#}")));
                        continue;
                    }
                };
                tracing::debug!(
                    row = %row.id,
                    elapsed_ms = resolve_started.elapsed().as_millis(),
                    "loader row resolved"
                );
                let inject = merged_inject(&row, &resolved);
                let missing = inject
                    .iter()
                    .filter(|service| !self.context.has(&scope.service_key(service)))
                    .cloned()
                    .collect::<Vec<_>>();
                if !missing.is_empty() {
                    self.loader.upsert(LoaderEntrySnapshot {
                        id: row.id.clone(),
                        patch_id: row.id.clone(),
                        name: row.name.clone(),
                        is_tree: false,
                        fiber_live: false,
                        disabled: false,
                        failure_diagnostic: None,
                        pending: Some(LoaderEntryPending { inject, missing }),
                    });
                    waiting.push((row, scope));
                    continue;
                }
                let needs = row.needs(&resolved, &scope);
                let mount_started = std::time::Instant::now();
                let (mounted, _) =
                    mount_row(&row, resolved, scope, &self.context, &self.facade, &self.loader)
                        .await;
                tracing::debug!(
                    row = %row.id,
                    elapsed_ms = mount_started.elapsed().as_millis(),
                    "loader row mounted"
                );
                match mounted {
                    Ok(runtime) => {
                        progress = true;
                        self.rows.insert(&row, runtime, needs);
                        self.loader.upsert(LoaderEntrySnapshot {
                            id: row.id.clone(),
                            patch_id: row.id.clone(),
                            name: row.name.clone(),
                            is_tree: false,
                            fiber_live: true,
                            disabled: false,
                            failure_diagnostic: None,
                            pending: None,
                        });
                        change.added.push(row.id);
                    }
                    Err(error) => {
                        self.rows.note_failure(&row, true);
                        self.loader.upsert(LoaderEntrySnapshot {
                            id: row.id.clone(),
                            patch_id: row.id.clone(),
                            name: row.name.clone(),
                            is_tree: false,
                            fiber_live: false,
                            disabled: false,
                            failure_diagnostic: Some(inventory_failure_diagnostic(&format!(
                                "{error:#}"
                            ))),
                            pending: None,
                        });
                        change.warnings.push(row.diagnostic(format!("{error:#}")));
                    }
                }
            }
            if !progress || waiting.is_empty() {
                for (row, _) in waiting {
                    if self.rows.reported(&row).is_none() {
                        self.rows.note_failure(&row, false);
                        change
                            .warnings
                            .push(row.diagnostic("missing required services"));
                    }
                }
                break;
            }
            pending = waiting;
        }
        Ok(change)
    }
}

/// Mount providers before waiting consumers. Required failures unwind the runtime.
/// Optional failures are returned as diagnostics once no further activation can progress.
pub async fn activate(
    entries: Vec<Value>,
    registry: &Registry,
    bridge: Arc<dyn JsBridge>,
    base_scope: EvalScope,
    required_ids: &[String],
) -> Result<Booted> {
    activate_with(entries, registry, bridge, base_scope, required_ids, &[]).await
}

/// Mount application-owned providers before resolving any profile entry.
pub async fn activate_with(
    entries: Vec<Value>,
    registry: &Registry,
    bridge: Arc<dyn JsBridge>,
    base_scope: EvalScope,
    required_ids: &[String],
    providers: &[&dyn Plugin],
) -> Result<Booted> {
    activate_with_bridge_provider(
        entries,
        registry,
        bridge,
        base_scope,
        required_ids,
        providers,
        BridgeProviderLifetime::Owned,
    )
    .await
}

/// Mount a nested loader realm sharing a bridge owned by its containing runtime.
///
/// The scoped realm still receives the facade service and disposes every plugin
/// activation it mounted, but tearing down the realm must not shut down the
/// worker process. Worker service objects are process-wide in the oracle and
/// in this compatibility backend; destroying them with one preset realm makes
/// later root-realm activations observe only their sanitized `null` service
/// projections.
pub async fn activate_scoped_with(
    entries: Vec<Value>,
    registry: &Registry,
    bridge: Arc<dyn JsBridge>,
    base_scope: EvalScope,
    required_ids: &[String],
    providers: &[&dyn Plugin],
) -> Result<Booted> {
    activate_with_bridge_provider(
        entries,
        registry,
        bridge,
        base_scope,
        required_ids,
        providers,
        BridgeProviderLifetime::Shared,
    )
    .await
}

enum BridgeProviderLifetime {
    Owned,
    Shared,
}

async fn activate_with_bridge_provider(
    entries: Vec<Value>,
    registry: &Registry,
    bridge: Arc<dyn JsBridge>,
    base_scope: EvalScope,
    required_ids: &[String],
    providers: &[&dyn Plugin],
    bridge_lifetime: BridgeProviderLifetime,
) -> Result<Booted> {
    let namespace = NEXT_REALM_NAMESPACE.fetch_add(1, Ordering::Relaxed);
    let rows: Vec<Row> = entries
        .into_iter()
        .map(|value| Row::parse(value, namespace, &base_scope.isolation_realms))
        .collect::<Result<_>>()?;
    let mut ids = HashSet::new();
    for row in &rows {
        row.validate_ids(&mut ids)?;
    }
    let mut runtime = Runtime::new();
    let provider = match bridge_lifetime {
        BridgeProviderLifetime::Owned => JsBridgeProvider::new(bridge.clone()),
        BridgeProviderLifetime::Shared => JsBridgeProvider::shared(bridge.clone()),
    };
    let reader = ScopeReader(OnceLock::new());
    runtime.mount(&reader).await?;
    let loader_service = LoaderService::install(flatten_loader_entries(&rows));
    let settled = dsh_cordis::HostSettled::default();
    let loader_provider = LoaderServiceProvider {
        service: loader_service.clone(),
        settled: settled.clone(),
    };
    if let Err(error) = runtime.mount(&loader_provider).await {
        runtime.shutdown().await;
        return Err(error);
    }
    if let Err(error) = runtime.mount(&provider).await {
        runtime.shutdown().await;
        return Err(error);
    }
    for provider in providers {
        if let Err(error) = runtime.mount(*provider).await {
            runtime.shutdown().await;
            return Err(error);
        }
    }
    let live_rows = LiveRows::default();
    if let Err(error) = runtime.mount(&RowsHost(live_rows.clone())).await {
        runtime.shutdown().await;
        return Err(error);
    }
    let context = reader.0.get().expect("mounted loader scope");
    let facade = provider.facade();
    let entry_configs = collect_loader_configs(&rows);
    bridge.add_host_service_handler(Arc::new(LoaderEntryConfigsHandler {
        configs: entry_configs,
    }));
    let mut pending: Vec<Pending> = rows.into_iter().map(Into::into).collect();
    let mut active = Vec::new();
    let mut activations = Vec::new();
    let mut disabled_ids = HashSet::new();
    let mut warnings = Vec::new();
    // Entries observed in the activation stream, and the subset whose
    // disabled expression evaluated true. Required ids missing from the tree
    // or disabled do not affect startup; only an enabled listed entry that
    // failed to activate rejects boot.
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut deferred = Vec::new();
    let mut host_settled = false;
    loop {
        let mut progress = false;
        let mut waiting = Vec::new();
        for Pending {
            mut row,
            resolved,
            mut disabled,
        } in pending
        {
            // Oracle `!!js` enablement expressions observe the entry list as it
            // existed before the row being evaluated. Keep that order snapshot
            // before recording this row; the decision is then frozen even when
            // dependency waiting retries construct a later activation scope.
            let visible_patch_ids = seen_ids.clone();
            seen_ids.insert(row.id.clone());
            let mut scope = base_scope.clone();
            scope.merge_context(context);
            scope.isolation_realms.clone_from(&row.realms);
            // `loader` is a native service object, so the generic bridge scope
            // records only its presence. The oracle evaluates `!!js` against the
            // live loader entry tree; project the serializable entry facts here
            // and let the worker reconstruct its loader facade around them.
            scope.services.insert(
                "loader".into(),
                loader_entries_json(
                    loader_service
                        .entries()
                        .iter()
                        .filter(|entry| visible_patch_ids.contains(&entry.patch_id)),
                ),
            );
            if disabled.is_none() {
                match facade.resolve_disabled(row.disabled.as_ref(), &scope).await {
                    Ok(value) => disabled = Some(value),
                    Err(error) => {
                        warnings.push(row.diagnostic(error.to_string()));
                        continue;
                    }
                }
            }
            if disabled == Some(true) {
                loader_service.mark_disabled(&row.id);
                disabled_ids.insert(row.id.clone());
                continue;
            }
            // Enablement expressions use the pre-row snapshot above. Activation
            // observes the entry objects the oracle group creates for the whole
            // update, including trailing rows that never activate in this worker.
            scope.services.insert(
                "loader".into(),
                loader_entries_json(loader_service.entries().iter()),
            );
            let resolved = match resolved {
                Some(resolved) => resolved,
                None => match resolve(&row, registry, bridge.as_ref()).await {
                    Ok(resolved) => resolved,
                    Err(error) => {
                        let message = format!("{error:#}");
                        loader_service.mark_failure(&row.id, &message);
                        warnings.push(row.diagnostic(message));
                        continue;
                    }
                },
            };
            if !host_settled
                && matches!(&resolved, Resolved::Native(factory) if factory.requires_settled_host())
            {
                deferred.push(Pending {
                    row,
                    resolved: Some(resolved),
                    disabled,
                });
                continue;
            }
            let inject = merged_inject(&row, &resolved);
            let missing = inject
                .iter()
                .filter(|service| !context.has(&scope.service_key(service)))
                .cloned()
                .collect::<Vec<_>>();
            if !missing.is_empty() {
                loader_service.mark_pending(&row.id, inject, missing);
                push_loader_entry_state(bridge.as_ref(), &loader_service, &row.id).await;
                waiting.push(Pending {
                    row,
                    resolved: Some(resolved),
                    disabled,
                });
                continue;
            }
            let (result, kind) = match resolved {
                Resolved::Group => {
                    waiting.extend(
                        row.children
                            .take()
                            .expect("group row")
                            .into_iter()
                            .map(Pending::from),
                    );
                    (Ok(()), ActivationKind::Group)
                }
                resolved => {
                    let needs = row.needs(&resolved, &scope);
                    let (mounted, kind) =
                        mount_row(&row, resolved, scope, context, &facade, &loader_service).await;
                    (mounted.map(|child| live_rows.insert(&row, child, needs)), kind)
                }
            };
            match result {
                Ok(()) => {
                    progress = true;
                    loader_service.mark_fiber_live(&row.id);
                    activations.push(ActivationRecord {
                        id: row.id.clone(),
                        name: row.name.clone(),
                        kind,
                    });
                    active.push(row.id);
                }
                Err(error) => {
                    live_rows.note_failure(&row, true);
                    let message = format!("{error:#}");
                    loader_service.mark_failure(&row.id, &message);
                    warnings.push(row.diagnostic(message));
                }
            }
        }
        if !progress {
            if !deferred.is_empty() {
                host_settled = true;
                settled.settle();
                deferred.append(&mut waiting);
                pending = std::mem::take(&mut deferred);
                continue;
            }
            for item in waiting {
                let Row { realms, .. } = &item.row;
                let resolved = item.resolved.expect("waiting entry resolved");
                let scope = EvalScope {
                    isolation_realms: realms.clone(),
                    ..EvalScope::default()
                };
                let inject = merged_inject(&item.row, &resolved);
                let missing = inject
                    .iter()
                    .filter(|key| !context.has(&scope.service_key(key)))
                    .cloned()
                    .collect::<Vec<_>>();
                loader_service.mark_pending(&item.row.id, inject, missing.clone());
                push_loader_entry_state(bridge.as_ref(), &loader_service, &item.row.id).await;
                live_rows.note_failure(&item.row, false);
                warnings.push(
                    item.row
                        .diagnostic(format!("missing required services: {}", missing.join(", "))),
                );
            }
            break;
        }
        pending = waiting;
    }
    settled.settle();

    let failed = required_ids
        .iter()
        .filter(|id| seen_ids.contains(*id) && !disabled_ids.contains(*id) && !active.contains(id))
        .map(|id| {
            warnings
                .iter()
                .find(|warning| &warning.id == id)
                .cloned()
                .unwrap_or_else(|| Diagnostic {
                    id: id.clone(),
                    name: String::new(),
                    message: "required entry did not activate".into(),
                })
        })
        .collect::<Vec<_>>();
    if !failed.is_empty() {
        runtime.shutdown().await;
        return Err(StartupError(failed).into());
    }
    let live = LiveLoader {
        rows: live_rows,
        registry: registry.clone(),
        bridge,
        facade,
        base_scope,
        context: context.clone(),
        loader: loader_service,
        namespace,
    };
    if let Err(error) = context.provide(LIVE_LOADER_SERVICE_KEY, Arc::new(live.clone())) {
        runtime.shutdown().await;
        return Err(error.into());
    }
    Ok(Booted {
        runtime,
        live,
        active,
        activations,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::js_bridge::DisabledJsBridge;
    use dsh_prelude::tokio::{self};

    #[test]
    fn inactive_diagnostics_match_oracle_reload_text() {
        let apply = Diagnostic {
            id: "pm-fixture-throw".into(),
            name: "pm-fixture-throw".into(),
            message: "mount plugin pm-fixture-throw (pm-fixture-throw): plugin `pm-fixture-throw` (pm-fixture-throw) failed during apply: fixture apply exploded".into(),
        };
        assert_eq!(
            inactive_diagnostic_line(&apply),
            "pm-fixture-throw (pm-fixture-throw): Error: fixture apply exploded"
        );
        assert_eq!(
            activation_diagnostic("dsh", &[apply]),
            "dsh: warning: 1 entry did not activate\npm-fixture-throw (pm-fixture-throw): Error: fixture apply exploded"
        );
        let pending = Diagnostic {
            id: "consumer".into(),
            name: "consumer".into(),
            message: "missing required services: alpha, beta".into(),
        };
        assert_eq!(
            inactive_diagnostic_line(&pending),
            "consumer (consumer): pending (waiting for services: alpha, beta)"
        );
    }

    #[test]
    fn inventory_failure_keeps_the_oracle_apply_error() {
        let loader = LoaderService::install(vec![LoaderEntrySnapshot {
            id: "pm-fixture-throw".into(),
            patch_id: "pm-fixture-throw".into(),
            name: "pm-fixture-throw".into(),
            is_tree: false,
            fiber_live: false,
            disabled: false,
            failure_diagnostic: None,
            pending: None,
        }]);
        loader.mark_failure(
            "pm-fixture-throw",
            "mount plugin pm-fixture-throw (pm-fixture-throw): plugin `pm-fixture-throw` (pm-fixture-throw) failed during apply: fixture apply exploded",
        );
        assert_eq!(
            loader.entries()[0].failure_diagnostic.as_deref(),
            Some("fixture apply exploded")
        );
        loader.mark_fiber_live("pm-fixture-throw");
        assert_eq!(loader.entries()[0].failure_diagnostic, None);
    }

    struct Provider;

    #[async_trait]
    impl Plugin for Provider {
        fn name(&self) -> &'static str {
            "provider"
        }
        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("data", Arc::new(21_u32))?;
            Ok(())
        }
    }

    struct Factory;

    impl NativeFactory for Factory {
        fn required_services(&self) -> &[String] {
            &[]
        }
        fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
            Ok(Arc::new(Provider))
        }
    }

    struct Consumer;

    struct Configured(u64);

    #[async_trait]
    impl Plugin for Configured {
        fn name(&self) -> &'static str {
            "configured"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            ctx.provide("configured", Arc::new(self.0))?;
            ensure!(self.0 != 2, "mount rejected after registering service");
            Ok(())
        }
    }

    impl NativeFactory for Configured {
        fn required_services(&self) -> &[String] {
            &[]
        }

        fn supports_live_config(&self) -> bool {
            true
        }

        fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
            let value = config["value"]
                .as_u64()
                .ok_or_else(|| anyhow!("not a number"))?;
            Ok(Arc::new(Self(value)))
        }
    }

    #[tokio::test]
    async fn live_entry_rejects_invalid_and_restores_old_activation_on_failed_replace() {
        let mut registry = Registry::default();
        registry
            .register("configured", Arc::new(Configured(0)))
            .unwrap();
        let boot = activate(
            vec![json!({"id":"configured", "name":"configured", "config":{"value":1}})],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &["configured".into()],
        )
        .await
        .unwrap();
        let loader = boot.runtime.get::<LoaderService>("loader").unwrap();
        let entry = loader.live_native_entry("configured").unwrap();
        let revision = entry.config().unwrap().revision;
        assert!(
            entry
                .validate(revision, &json!({"value":"bad"}))
                .await
                .is_err()
        );
        assert_eq!(*boot.runtime.get::<u64>("configured").unwrap(), 1);
        assert!(entry.replace(json!({"value":2})).await.is_err());
        assert_eq!(*boot.runtime.get::<u64>("configured").unwrap(), 1);
        assert_eq!(entry.config().unwrap().revision, revision);
        entry.replace(json!({"value":3})).await.unwrap();
        assert_eq!(*boot.runtime.get::<u64>("configured").unwrap(), 3);
        assert!(entry.validate(revision, &json!({"value":4})).await.is_err());
        boot.runtime.shutdown().await;
        assert!(entry.config().is_none());
        assert!(loader.live_native_entry("configured").is_none());
    }

    #[async_trait]
    impl Plugin for Consumer {
        fn name(&self) -> &'static str {
            "consumer"
        }
        async fn apply(&self, _: &Context) -> Result<()> {
            Ok(())
        }
    }

    struct ConsumerFactory;

    impl NativeFactory for ConsumerFactory {
        fn required_services(&self) -> &[String] {
            &[]
        }
        fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
            Ok(Arc::new(Consumer))
        }
    }

    #[tokio::test]
    async fn absent_required_entries_are_ignored() {
        let boot = activate(
            vec![],
            &Registry::default(),
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &["agent-loop".into()],
        )
        .await
        .unwrap();
        assert!(boot.active.is_empty());
    }

    #[tokio::test]
    async fn disabled_required_entries_are_ignored_without_resolution() {
        let boot = activate(
            vec![json!({"id":"agent-loop", "name":"absent", "disabled":true})],
            &Registry::default(),
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &["agent-loop".into()],
        )
        .await
        .unwrap();
        assert!(boot.active.is_empty());
    }

    #[tokio::test]
    async fn required_children_of_disabled_groups_do_not_fail_startup() {
        let boot = activate(
            vec![json!({
                "id":"group",
                "name":"group",
                "group":true,
                "disabled":true,
                "config":[{"id":"required-child", "name":"absent"}],
            })],
            &Registry::default(),
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &["required-child".into()],
        )
        .await
        .unwrap();
        assert!(boot.active.is_empty());
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn live_loader_mounts_added_rows_and_disposes_dropped_or_disabled_rows() {
        let mut registry = Registry::default();
        registry.register("provide", Arc::new(Factory)).unwrap();
        registry.register("use", Arc::new(ConsumerFactory)).unwrap();
        let boot = activate(
            vec![json!({"id":"provide", "name":"provide"})],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert!(boot.runtime.has("data"));
        // Install: a row that waits for an earlier added provider mounts after it.
        let change = boot
            .live
            .reconcile(vec![
                json!({"id":"use", "name":"use", "inject":["data"]}),
                json!({"id":"provide", "name":"provide"}),
            ])
            .await
            .unwrap();
        assert_eq!(change.added, ["use"]);
        assert!(change.removed.is_empty());
        assert_eq!(boot.live.running(), ["provide", "use"]);
        // Disable: the row's services leave the realm and its consumer stops.
        let both = |provide: Value| {
            vec![json!({"id":"use", "name":"use", "inject":["data"]}), provide]
        };
        let change = boot
            .live
            .reconcile(both(json!({"id":"provide", "name":"provide", "disabled": true})))
            .await
            .unwrap();
        assert_eq!(change.removed, ["provide"]);
        assert_eq!(change.stopped, ["use"]);
        assert!(!boot.runtime.has("data"));
        assert!(boot.live.running().is_empty());
        // Enable: the consumer remounts once its provider runs again.
        let change = boot
            .live
            .reconcile(both(json!({"id":"provide", "name":"provide"})))
            .await
            .unwrap();
        assert_eq!(change.added, ["provide", "use"]);
        // Config change: the row remounts and restarts its consumer.
        let change = boot
            .live
            .reconcile(both(json!({"id":"provide", "name":"provide", "config":{"v":2}})))
            .await
            .unwrap();
        assert_eq!(change.reloaded, ["provide"]);
        assert_eq!(change.stopped, ["use"]);
        assert_eq!(change.added, ["provide", "use"]);
        // Remove: dropped rows dispose.
        let change = boot
            .live
            .reconcile(vec![json!({"id":"provide", "name":"provide", "config":{"v":2}})])
            .await
            .unwrap();
        assert_eq!(change.removed, ["use"]);
        assert!(change.added.is_empty());
        assert!(boot.runtime.has("data"));
        boot.runtime.shutdown().await;
        assert!(boot.live.running().is_empty());
    }

    #[tokio::test]
    async fn object_inject_keys_are_dependencies_even_when_intercept_config_is_false() {
        let mut registry = Registry::default();
        registry.register("provide", Arc::new(Factory)).unwrap();
        registry.register("use", Arc::new(ConsumerFactory)).unwrap();
        let boot = activate(
            vec![
                json!({"id":"use", "name":"use", "inject":{"data":false}}),
                json!({"id":"provide", "name":"provide"}),
            ],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert_eq!(boot.active, ["provide", "use"]);
        boot.runtime.shutdown().await;
    }

    struct InjectedConsumerFactory {
        required: Vec<String>,
    }

    impl NativeFactory for InjectedConsumerFactory {
        fn required_services(&self) -> &[String] {
            &self.required
        }
        fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
            Ok(Arc::new(Consumer))
        }
    }

    #[tokio::test]
    async fn unresolved_inject_entries_remain_visible_as_pending() {
        let mut registry = Registry::default();
        registry
            .register(
                "use",
                Arc::new(InjectedConsumerFactory {
                    required: vec!["slots".into()],
                }),
            )
            .unwrap();
        let boot = activate(
            vec![json!({"id":"client", "name":"use", "inject":["extra"]})],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert!(boot.active.is_empty());
        assert_eq!(
            boot.warnings[0].message,
            "missing required services: extra, slots"
        );
        let entry = &boot.live.loader.entries()[0];
        assert!(!entry.fiber_live);
        let pending = entry.pending.as_ref().expect("pending entry");
        assert_eq!(pending.inject, ["extra", "slots"]);
        assert_eq!(pending.missing, ["extra", "slots"]);
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn legacy_activation_scope_includes_trailing_pending_entries() {
        use dsh_cordis::js_bridge::{EvalValue, JsServiceValue, NodeJsBridge};

        struct Resolver(String);

        impl LegacyResolver for Resolver {
            fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
                Ok(Some(LegacyModule {
                    specifier: name.to_owned(),
                    base_url: Some(self.0.clone()),
                }))
            }
        }

        let dir = std::env::temp_dir().join(format!(
            "dsh-loader-trailing-entries-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("inspect.mjs"),
            r#"
export function apply(ctx) {
  const ids = [...ctx.loader.entries()].map((entry) => entry.id);
  if (!ids.includes('clawshell-client')) throw new Error('clawshell-client entry missing: ' + ids.join(','));
  ctx.provide('observedEntries', ids);
}
"#,
        )
        .unwrap();
        let clawshell = dir.join("node_modules/dsh-clawshell/lib");
        std::fs::create_dir_all(&clawshell).unwrap();
        std::fs::write(
            dir.join("node_modules/dsh-clawshell/package.json"),
            r#"{"name":"dsh-clawshell","type":"module","exports":{"./client":"./lib/client.js"}}"#,
        )
        .unwrap();
        std::fs::write(
            clawshell.join("client.js"),
            "export const inject = ['slots'];\nexport function apply() {}\n",
        )
        .unwrap();
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Resolver(dir.to_string_lossy().into_owned())));
        let bridge = Arc::new(NodeJsBridge::default());
        let boot = activate(
            vec![
                json!({"id":"inspect", "name":"./inspect.mjs"}),
                json!({"id":"clawshell-client", "name":"dsh-clawshell/client"}),
            ],
            &registry,
            bridge.clone(),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert_eq!(boot.active, ["inspect"]);
        assert_eq!(
            boot.runtime
                .get_str::<JsServiceValue>("observedEntries")
                .unwrap()
                .0,
            json!(["inspect", "clawshell-client"])
        );
        let states = bridge
            .eval_expression(
                "[...ctx.loader.entries()].map((entry) => ({ id: entry.id, state: entry.fiber?.state, inject: Object.keys(entry.fiber?.inject ?? {}), hasUid: typeof entry.fiber?.uid === 'number' }))",
                &EvalScope::default(),
            )
            .await
            .unwrap();
        assert_eq!(
            states,
            EvalValue::Value(json!([
                {"id":"inspect", "state":2, "inject":[], "hasUid":true},
                {"id":"clawshell-client", "state":0, "inject":["slots"], "hasUid":true},
            ]))
        );
        boot.runtime.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn live_loader_reports_unresolvable_added_rows_as_pending() {
        let mut registry = Registry::default();
        registry.register("use", Arc::new(ConsumerFactory)).unwrap();
        let boot = activate(
            vec![],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        let change = boot
            .live
            .reconcile(vec![json!({"id":"use", "name":"use", "inject":["data"]})])
            .await
            .unwrap();
        assert!(change.added.is_empty());
        let entry = &boot.live.loader.entries()[0];
        assert_eq!(entry.id, "use");
        let pending = entry.pending.as_ref().expect("pending entry");
        assert_eq!(pending.inject, ["data"]);
        assert_eq!(pending.missing, ["data"]);
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn disabled_expression_is_not_reevaluated_while_waiting_for_inject() {
        let mut registry = Registry::default();
        registry.register("provide", Arc::new(Factory)).unwrap();
        registry.register("use", Arc::new(ConsumerFactory)).unwrap();
        let bridge = Arc::new(dsh_cordis::js_bridge::NodeJsBridge::default());
        let boot = activate(
            vec![
                json!({
                    "id":"use",
                    "name":"use",
                    "disabled": dsh_cordis::js_bridge::js_expr_node("ctx.get('data')"),
                    "inject":["data"],
                }),
                json!({"id":"provide", "name":"provide"}),
            ],
            &registry,
            bridge,
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert_eq!(boot.active, ["provide", "use"]);
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn an_earlier_entry_waits_for_a_group_provider() {
        let mut registry = Registry::default();
        registry.register("provide", Arc::new(Factory)).unwrap();
        let rows = vec![
            json!({"id":"use", "name":"group", "group":true, "config":[], "inject":["data"]}),
            json!({"id":"provide", "name":"provide"}),
            json!({"id":"optional", "name":"absent"}),
        ];
        let boot = activate(
            rows,
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &["use".into()],
        )
        .await
        .unwrap();
        assert_eq!(boot.active, ["provide", "use"]);
        assert_eq!(boot.activations[0].kind, ActivationKind::Native);
        assert_eq!(boot.activations[1].kind, ActivationKind::Group);
        assert_eq!(boot.warnings[0].id, "optional");
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn host_settled_factory_sees_services_from_later_groups() {
        struct SnapshotFactory;
        struct Snapshot;

        impl NativeFactory for SnapshotFactory {
            fn required_services(&self) -> &[String] {
                &[]
            }

            fn requires_settled_host(&self) -> bool {
                true
            }

            fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
                Ok(Arc::new(Snapshot))
            }
        }

        #[async_trait]
        impl Plugin for Snapshot {
            fn name(&self) -> &'static str {
                "snapshot"
            }

            async fn apply(&self, ctx: &Context) -> Result<()> {
                ctx.provide(
                    "captured",
                    ctx.get::<u32>("data").expect("settled provider"),
                )?;
                Ok(())
            }
        }

        let mut registry = Registry::default();
        registry
            .register("snapshot", Arc::new(SnapshotFactory))
            .unwrap();
        registry.register("provider", Arc::new(Factory)).unwrap();
        let boot = activate(
            vec![
                json!({"id": "snapshot", "name": "snapshot"}),
                json!({"id": "group", "name": "cordis:group", "group": true, "config": [
                    {"id": "provider", "name": "provider"}
                ]}),
            ],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert_eq!(*boot.runtime.get::<u32>("captured").unwrap(), 21);
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn activation_publishes_a_settled_host_signal() {
        let mut registry = Registry::default();
        registry.register("provider", Arc::new(Factory)).unwrap();
        let boot = activate(
            vec![json!({"id": "provider", "name": "provider"})],
            &registry,
            Arc::new(DisabledJsBridge::default()),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        let settled = boot
            .runtime
            .get::<dsh_cordis::HostSettled>(dsh_cordis::HOST_SETTLED_SERVICE_KEY)
            .expect("settled signal");
        assert!(settled.is_settled());
        settled.wait().await;
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn legacy_groups_share_services_only_within_their_loader_realm() {
        use dsh_cordis::js_bridge::{JsServiceValue, NodeJsBridge};

        struct Resolver(String);

        impl LegacyResolver for Resolver {
            fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
                Ok(Some(LegacyModule {
                    specifier: name.to_owned(),
                    base_url: Some(self.0.clone()),
                }))
            }
        }

        let dir =
            std::env::temp_dir().join(format!("dsh-loader-group-realms-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("provider.mjs"),
            "export function apply(ctx, config) { ctx.provide('value', { get: () => config.value }); }",
        )
        .unwrap();
        std::fs::write(
            dir.join("consumer.mjs"),
            "export const inject = ['value']; export function apply(ctx) { ctx.provide('observed', ctx.value.get()); }",
        )
        .unwrap();
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Resolver(dir.to_string_lossy().into_owned())));
        let bridge = Arc::new(NodeJsBridge::default());
        let boot =
            async |value: u32| {
                activate_scoped_with(
                vec![json!({
                    "id": "group",
                    "name": "cordis:group",
                    "group": true,
                    "isolate": {"value": true, "observed": true},
                    "config": [
                        {"id": "consumer", "name": "./consumer.mjs"},
                        {"id": "provider", "name": "./provider.mjs", "config": {"value": value}},
                    ],
                })],
                &registry,
                bridge.clone(),
                EvalScope::default(),
                &[],
                &[],
            ).await.unwrap()
            };
        let first = boot(1).await;
        let second = boot(2).await;
        for (boot, value) in [(first, 1), (second, 2)] {
            assert!(boot.warnings.is_empty(), "{:?}", boot.warnings);
            assert!(!boot.runtime.has("value"));
            let observed = boot
                .runtime
                .service_names()
                .into_iter()
                .find(|name| name.ends_with(":observed"))
                .unwrap();
            assert_eq!(
                boot.runtime.get_str::<JsServiceValue>(&observed).unwrap().0,
                json!(value)
            );
            boot.runtime.shutdown().await;
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn scoped_realm_disposal_preserves_shared_worker_service_projections() {
        use dsh_cordis::js_bridge::{
            JsBridgePlugin, JsBridgeProvider, JsPluginSpec, JsServiceValue, NodeJsBridge,
        };

        let dir =
            std::env::temp_dir().join(format!("dsh-loader-scoped-bridge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("settings.mjs"),
            r#"
class Settings {
  configure() { return () => {}; }
}
export function apply(ctx) {
  ctx.provide('settings', new Settings());
}
"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("consumer.mjs"),
            r#"
export function apply(ctx) {
  ctx.inject(['settings'], (child) => {
    child.settings.configure({ auto: false }, ctx.fiber);
    let seen = false;
    child.on('web/providers-changed', () => { seen = true; });
    const listeners = child.events.dispatch('emit', ['web/providers-changed']);
    if (listeners.length !== 1) throw new Error('events.dispatch did not enumerate the listener');
    listeners[0]();
    if (!seen) throw new Error('events.dispatch listener did not execute');
    child.provide('settingsProjected', 'live');
  });
}
"#,
        )
        .unwrap();

        let bridge = Arc::new(NodeJsBridge::default());
        let mut root = Runtime::new();
        root.mount(&JsBridgeProvider::new(bridge.clone()))
            .await
            .unwrap();
        let base_url = dir.to_string_lossy().into_owned();
        root.mount(&JsBridgePlugin::new(
            JsPluginSpec::new("settings", "./settings.mjs").with_base_url(base_url.clone()),
        ))
        .await
        .unwrap();

        let scoped = activate_scoped_with(
            vec![],
            &Registry::default(),
            bridge,
            EvalScope::default(),
            &[],
            &[],
        )
        .await
        .unwrap();
        scoped.runtime.shutdown().await;

        root.mount(&JsBridgePlugin::new(
            JsPluginSpec::new("consumer", "./consumer.mjs").with_base_url(base_url),
        ))
        .await
        .unwrap();
        assert_eq!(
            root.get_str::<JsServiceValue>("settingsProjected")
                .unwrap()
                .0,
            json!("live")
        );
        root.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
