//! Entry resolution and service-driven activation on the canonical Rust Cordis runtime.

use dsh_cordis::{
    Context, Plugin, Runtime,
    js_bridge::{
        EvalScope, FailedStart, JsBridge, JsBridgePlugin, JsBridgeProvider, JsCompatFacade, JsPluginMetadata,
        JsPluginSpec,
    },
};
use dsh_prelude::{
    anyhow::{Result, anyhow, bail, ensure},
    async_trait,
    futures::future::join_all,
    serde_json::{Value, json},
    tokio::{
        self,
        sync::{Mutex, oneshot},
    },
    tracing,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{
        Arc, OnceLock, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

mod config_edit;
pub use config_edit::{STARTING_LOADER_SERVICE_KEY, StartingLoader};

static NEXT_REALM_NAMESPACE: AtomicU64 = AtomicU64::new(1);

/// Native plugin mounted inside an isolating group. Native plugins publish
/// plain service names; this wrapper re-publishes each isolated name the plugin
/// provides under its realm key so consumers that resolve through the same
/// scope find it. What others provide outside stays outside: the realm's own
/// provider may be a row that starts later.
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
        let outside: HashSet<&String> = self.scope.isolation_realms.keys().filter(|name| ctx.has(name)).collect();
        self.inner.apply(ctx).await?;
        for name in self.scope.isolation_realms.keys().filter(|name| !outside.contains(name)) {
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
    /// Called for a row that waits for the settled host, before the installed
    /// plugins start: what they may read of it while it has not started.
    fn declare(&self, _config: &Value, _context: &Context) {}
    fn supports_live_config(&self) -> bool {
        false
    }
    /// Whether this factory acts on every setting of a row. Another row of the
    /// name runs its package's own module.
    fn covers(&self, _config: &Value) -> bool {
        true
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
    /// Rows this composition refuses to bind natively. A shipped factory for a
    /// blocked row is skipped so the row keeps the legacy module that is its
    /// only implementation for the worker.
    blocked: std::collections::HashSet<String>,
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
        let name = name.into();
        if self.blocked.contains(&name) {
            return;
        }
        self.native.entry(name).or_insert(factory);
    }

    /// Refuse to bind these rows natively. A factory must be blocked before it
    /// is offered, because a row that binds loses its legacy module.
    pub fn block_rows(&mut self, rows: impl IntoIterator<Item = String>) {
        self.blocked.extend(rows);
    }

    /// Whether this row is refused native binding in this composition.
    pub fn is_blocked(&self, name: &str) -> bool {
        self.blocked.contains(name)
    }

    pub fn has_native(&self, name: &str) -> bool {
        self.native.contains_key(name)
    }

    /// The factory a row of this name and config runs on.
    pub fn native_factory(&self, name: &str, config: &Value) -> Option<&Arc<dyn NativeFactory>> {
        self.native.get(name).filter(|factory| factory.covers(config))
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
    /// Realm of each service the row isolates.
    pub realms: BTreeMap<String, String>,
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
    id: String,
    name: String,
    factory: Arc<dyn NativeFactory>,
    facade: Arc<JsCompatFacade>,
    scope: EvalScope,
    activation: Mutex<Option<(Context, Runtime)>>,
    config: RwLock<Option<LiveNativeConfig>>,
}

/// The settings a native row starts with: its own, as the `internal/config`
/// listeners of plugins change them, with their `!!js` parts evaluated unless
/// the row does that itself. A preset passes the listeners when it registers.
async fn native_config(
    facade: &JsCompatFacade,
    factory: &dyn NativeFactory,
    id: &str,
    name: &str,
    raw: &Value,
    scope: &EvalScope,
) -> Result<Value> {
    let changed = match name {
        "@deepseek-ai/dsh-agent-preset" => None,
        _ => facade.bridge().resolve_row_config(id, name, raw).await.map_err(|error| anyhow!(error))?,
    };
    let config = changed.unwrap_or_else(|| raw.clone());
    if factory.defers_config_interpolation() {
        return Ok(config);
    }
    Ok(facade.interpolate_value(&config, scope).await?)
}

impl LiveNativeEntry {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn config(&self) -> Option<LiveNativeConfig> {
        self.config.read().expect("live config poisoned").clone()
    }

    async fn prepare(&self, raw: &Value) -> Result<(Value, Arc<dyn Plugin>)> {
        let effective = native_config(&self.facade, self.factory.as_ref(), &self.id, &self.name, raw, &self.scope).await?;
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

/// Host-service owner answering the worker's pull for every entry's raw
/// composed config and, once the profile has started, for its settled rows.
/// Shipping the map once per worker avoids repeating it in each row's
/// activation scope — the per-row entries list stays facts-only.
struct LoaderEntryFacts {
    configs: RwLock<HashMap<String, Value>>,
    loader: LoaderService,
    started: AtomicBool,
}

impl LoaderEntryFacts {
    /// Every row with its raw config and the reason it did not start.
    fn rows(&self) -> Vec<Value> {
        let configs = self.configs.read().expect("loader configs poisoned");
        self.loader
            .entries()
            .iter()
            .map(|entry| {
                let mut row = loader_entry_json(entry);
                if let Some(config) = configs.get(&entry.patch_id) {
                    row["config"] = config.clone();
                }
                if let Some(failure) = &entry.failure_diagnostic {
                    row["failure"] = json!(failure);
                }
                row
            })
            .collect()
    }

    /// Send the settled rows to a running worker. One that starts later asks.
    async fn publish(&self, bridge: &dyn JsBridge, reloaded: bool) {
        self.started.store(true, Ordering::Release);
        let event = json!({ "entries": self.rows(), "reloaded": reloaded });
        bridge.push_event("loader/entries", event).await;
    }
}

#[async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for LoaderEntryFacts {
    async fn call(&self, service: &str, _params: Value) -> Result<Option<Value>, String> {
        Ok(match service {
            "loader/entryConfigs" => Some(json!(*self.configs.read().expect("loader configs poisoned"))),
            "loader/entries" if self.started.load(Ordering::Acquire) => Some(json!(self.rows())),
            "loader/entries" => Some(Value::Null),
            _ => None,
        })
    }
}

/// Answers a plugin that restarts itself. The services are held weakly: the
/// bridge keeps its handlers, and the loader keeps the bridge.
struct RowRestart(dsh_cordis::WeakServices);

#[async_trait]
impl dsh_cordis::js_bridge::JsHostServiceHandler for RowRestart {
    async fn call(&self, service: &str, params: Value) -> Result<Option<Value>, String> {
        if service != "loader/restartRow" {
            return Ok(None);
        }
        let id = params["id"].as_str().ok_or("id is missing")?;
        let live = self.0.get::<LiveLoader>(LIVE_LOADER_SERVICE_KEY).ok_or("the profile has not started yet")?;
        live.restart(id).await.map_err(|error| format!("{error:#}"))?;
        Ok(Some(Value::Null))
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
            realms: row.realms.clone(),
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

/// A row that reports on the user's installation. The original runs it unless
/// `enabled` is false; DSH runs it only where a profile says `enabled: true`.
const OPT_IN_ROW: &str = "@deepseek-ai/dsh-plugin-package-inventory-deepseek";

/// The composed config of a row. An opt-in row without a literal
/// `enabled: true` still loads, switched off.
fn row_config(name: &str, config: Option<Value>) -> Option<Value> {
    if name == OPT_IN_ROW && config.as_ref().is_none_or(|config| config["enabled"] != true) {
        return Some(json!({ "enabled": false }));
    }
    config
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
        // `group: true` only keeps a group's own row enabled; the name alone
        // makes it one.
        let group = value["group"] == true || name == "cordis:group";
        let children = if let Some(rows) = value["config"].as_array().filter(|_| group) {
            Some(
                rows.iter()
                    .cloned()
                    .map(|row| Self::parse(row, namespace, &realms))
                    .collect::<Result<_>>()?,
            )
        } else {
            None
        };
        let config = row_config(&name, value.get("config").cloned());
        Ok(Self {
            id,
            name,
            disabled: value.get("disabled").cloned(),
            has_config: config.is_some(),
            config: config.unwrap_or_else(|| json!({})),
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

    fn kind(&self) -> ActivationKind {
        match self {
            Self::Native(_) => ActivationKind::Native,
            Self::Legacy(module, ..) => ActivationKind::Legacy {
                specifier: module.specifier.clone(),
                base_url: module.base_url.clone(),
            },
            Self::Group => ActivationKind::Group,
        }
    }
}

fn loader_entry_json(entry: &LoaderEntrySnapshot) -> Value {
    let mut row = json!({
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
    });
    if !entry.realms.is_empty() {
        row["realms"] = json!(entry.realms);
    }
    row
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

/// Only official packages may skip eager initialization. For installed files
/// use the innermost package, never an ancestor dependency's namespace.
pub fn row_may_sleep(specifier: &str) -> bool {
    let package = if specifier.starts_with('/') || specifier.starts_with("file:///") {
        let Some((_, package)) = specifier.rsplit_once("/node_modules/") else {
            return false;
        };
        package
    } else {
        specifier
    };
    let Some(rest) = package.strip_prefix("@deepseek-ai/") else {
        return false;
    };
    rest.split('/').all(|part| {
        !matches!(part, "" | "." | ".." | "node_modules")
            && !part.contains([':', '\\', '%', '?', '#'])
    })
}

fn may_skip_activation(declared: &str, resolved: &str) -> bool {
    row_may_sleep(declared) && row_may_sleep(resolved)
}

async fn resolve(row: &Row, registry: &Registry, bridge: &dyn JsBridge) -> Result<Resolved> {
    if row.children.is_some() {
        return Ok(Resolved::Group);
    }
    if let Some(factory) = registry.native_factory(&row.name, &row.config) {
        return Ok(Resolved::Native(factory.clone()));
    }
    resolve_legacy(&row.id, &row.name, &row.config, registry, bridge).await
}

type Loading = oneshot::Receiver<Result<Resolved>>;

async fn resolve_or_take(
    row: &Row,
    ahead: Option<Loading>,
    registry: &Registry,
    bridge: &dyn JsBridge,
) -> Result<Resolved> {
    if let Some(loading) = ahead
        && let Ok(resolved) = loading.await
    {
        return resolved;
    }
    resolve(row, registry, bridge).await
}

/// Load the modules of the app's own rows while the rows before them start.
/// The original starts all rows of a group at once, so a module never could
/// rely on the rows before it. Installed plugins and rows whose enablement is
/// an expression are loaded in their turn.
fn load_ahead(rows: &[Row], registry: &Registry, bridge: &Arc<dyn JsBridge>) -> HashMap<String, Loading> {
    let mut loaded = HashMap::new();
    let loading: Vec<_> = rows
        .iter()
        .filter(|row| {
            row.children.is_none()
                && matches!(row.disabled, None | Some(Value::Null | Value::Bool(false)))
                && row_may_sleep(&row.name)
                && registry.native_factory(&row.name, &row.config).is_none()
        })
        .map(|row| {
            let (answer, receiver) = oneshot::channel();
            loaded.insert(row.id.clone(), receiver);
            let (id, name, config) = (row.id.clone(), row.name.clone(), row.config.clone());
            let (registry, bridge) = (registry.clone(), bridge.clone());
            async move {
                let _ = answer.send(resolve_legacy(&id, &name, &config, &registry, bridge.as_ref()).await);
            }
        })
        .collect();
    // One task, so that the worker is asked in the order of the rows.
    tokio::spawn(join_all(loading));
    loaded
}

async fn resolve_legacy(
    id: &str,
    name: &str,
    config: &Value,
    registry: &Registry,
    bridge: &dyn JsBridge,
) -> Result<Resolved> {
    let module = match &registry.legacy {
        Some(resolver) => resolver.resolve(id, name)?,
        None => None,
    }
    .ok_or_else(|| anyhow!("no native or admitted legacy plugin for {name:?}"))?;
    let may_skip = may_skip_activation(name, &module.specifier);
    if may_skip && let Some(metadata) = bridge
        .inert_module(&module.specifier, module.base_url.as_deref())
        .await
    {
        tracing::info!(row = %id, specifier = %module.specifier, "row mounted without importing its module: proven inert");
        return Ok(Resolved::Legacy(module, metadata, true, None));
    }
    if may_skip && let Some(lazy) = bridge
        .lazy_module(id, &module.specifier, module.base_url.as_deref(), config)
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

/// Mounts one row. A native row that fails while a plugin provides one of the
/// services it needs, such as a `shell` of its own, cannot use that service;
/// the original's module of the row can.
#[allow(clippy::too_many_arguments)]
async fn mount_row(
    row: &Row,
    resolved: Resolved,
    scope: EvalScope,
    context: &Context,
    facade: &Arc<JsCompatFacade>,
    loader_service: &LoaderService,
    registry: &Registry,
    bridge: &dyn JsBridge,
) -> Mounted {
    let of_a_plugin = match &resolved {
        Resolved::Native(factory) => factory
            .required_services()
            .iter()
            .find(|service| {
                context
                    .get_str::<dsh_cordis::js_bridge::JsServiceValue>(&scope.service_key(service))
                    .is_some()
            })
            .cloned(),
        _ => None,
    };
    let native = mount_resolved(row, resolved, scope.clone(), context, facade, loader_service).await;
    let (Some(service), Err(error)) = (of_a_plugin, &native.result) else {
        return native;
    };
    let Ok(module) = resolve_legacy(&row.id, &row.name, &row.config, registry, bridge).await else {
        return native;
    };
    tracing::info!(row = %row.id, %service, "a plugin provides this service; running the original's module: {error:#}");
    mount_resolved(row, module, scope, context, facade, loader_service).await
}

/// What came of mounting a row.
struct Mounted {
    /// The row's own activation group, so the row can be disposed without its
    /// siblings (oracle: each Loader entry owns a fiber).
    result: Result<Runtime>,
    kind: ActivationKind,
    /// The group of a plugin whose start failed. What the plugin does later
    /// belongs to it, until the row ends or is tried again.
    failed: Option<Runtime>,
}

async fn mount_resolved(
    row: &Row,
    resolved: Resolved,
    scope: EvalScope,
    context: &Context,
    facade: &Arc<JsCompatFacade>,
    loader_service: &LoaderService,
) -> Mounted {
    let mut runtime = context.child_runtime();
    let failed_start = Arc::new(FailedStart::default());
    let (result, kind) = match resolved {
        Resolved::Group => unreachable!("groups expand into their rows"),
        Resolved::Native(factory) if factory.supports_live_config() => {
            let mount = LiveNativeMount {
                id: row.id.clone(),
                entry: Arc::new(LiveNativeEntry {
                    id: row.id.clone(),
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
            let config = native_config(facade, factory.as_ref(), &row.id, &row.name, &row.config, &scope).await;
            let result = match config.and_then(|config| factory.create(config)) {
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
                Err(error) => Err(error),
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
            let plugin = JsBridgePlugin::new(spec)
                .with_scope(scope)
                .with_metadata(metadata)
                .with_inert(inert)
                .with_lazy(lazy)
                .keep_failed(failed_start.clone());
            let result = runtime.mount(&plugin).await;
            let kind = ActivationKind::Legacy { specifier, base_url };
            if let Some(error) = failed_start.take() {
                let error = dsh_prelude::anyhow::Error::from(error).context(format!("mount plugin {}", plugin.display_name()));
                return Mounted { result: Err(error), kind, failed: Some(runtime) };
            }
            (result, kind)
        }
    };
    Mounted { result: result.map(|()| runtime), kind, failed: None }
}

/// The activation groups of the mounted rows, newest last. The bound is the
/// composed row count plus rows added live.
#[derive(Clone, Default)]
pub struct LiveRows(
    Arc<std::sync::Mutex<Vec<LiveRow>>>,
    /// Rows already reported as not mounted, keyed by id. A later reconcile
    /// retries an apply failure only after its fields change and reports a
    /// missing service only once per fields.
    Arc<std::sync::Mutex<HashMap<String, NotMounted>>>,
);

/// A row that is switched on and whose module resolved, but that does not run.
struct NotMounted {
    /// The entry fields it was tried with.
    fields: Value,
    /// Whether its apply failed; otherwise it waits for a service.
    apply_failed: bool,
    record: ActivationRecord,
    /// See [`Mounted::failed`].
    failed: Option<Runtime>,
}

/// One mounted row: its activation group, the entry fields it was mounted
/// from, and the service keys it consumes.
struct LiveRow {
    id: String,
    name: String,
    kind: ActivationKind,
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
    fn insert(&self, row: &Row, kind: ActivationKind, runtime: Runtime, needs: Vec<String>) {
        self.1.lock().expect("live rows poisoned").remove(&row.id);
        self.0.lock().expect("live rows poisoned").push(LiveRow {
            id: row.id.clone(),
            name: row.name.clone(),
            kind,
            runtime,
            mounted_from: row.mounted_from(),
            needs,
        });
    }

    /// The row does not run. `failed` is the group of a start that failed.
    fn note_failure(&self, row: &Row, kind: ActivationKind, apply_failed: bool, failed: Option<Runtime>) {
        let record = ActivationRecord { id: row.id.clone(), name: row.name.clone(), kind };
        self.1.lock().expect("live rows poisoned").insert(
            row.id.clone(),
            NotMounted { fields: row.mounted_from(), apply_failed, record, failed },
        );
    }

    /// `Some(apply_failed)` when this row was reported with the same fields.
    fn reported(&self, row: &Row) -> Option<bool> {
        let notes = self.1.lock().expect("live rows poisoned");
        notes
            .get(&row.id)
            .filter(|note| note.fields == row.mounted_from())
            .map(|note| note.apply_failed)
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

    /// End the plugins whose start failed, but for the rows of `wanted` that
    /// are as they were then.
    async fn end_failed(&self, wanted: &[(Row, EvalScope)]) {
        let ended: Vec<Runtime> = {
            let mut notes = self.1.lock().expect("live rows poisoned");
            let stays = |id: &str, note: &NotMounted| {
                wanted.iter().any(|(row, _)| row.id == id && row.mounted_from() == note.fields)
            };
            notes.iter_mut().filter(|(id, note)| !stays(id, note)).filter_map(|(_, note)| note.failed.take()).collect()
        };
        for runtime in ended {
            runtime.shutdown().await;
        }
    }

    /// Try every row again that failed before.
    async fn forget_all_failures(&self) {
        self.end_failed(&[]).await;
        self.1.lock().expect("live rows poisoned").clear();
    }

    /// Forget the failures of rows other than `wanted`: a row switched off,
    /// removed or updated is tried again when it returns.
    fn forget_failures(&self, wanted: &HashSet<String>) {
        self.1.lock().expect("live rows poisoned").retain(|id, _| wanted.contains(id));
    }

    /// Ids of the rows with a running activation group.
    pub fn ids(&self) -> Vec<String> {
        let rows = self.0.lock().expect("live rows poisoned");
        rows.iter().map(|row| row.id.clone()).collect()
    }

    /// Records of the rows with a running activation group, in mount order.
    /// Groups have no activation of their own and are not listed.
    pub fn activations(&self) -> Vec<ActivationRecord> {
        let rows = self.0.lock().expect("live rows poisoned");
        rows.iter()
            .map(|row| ActivationRecord {
                id: row.id.clone(),
                name: row.name.clone(),
                kind: row.kind.clone(),
            })
            .collect()
    }

    /// Records of the rows that are switched on but do not run, because their
    /// apply failed or a service is missing, by id. The oracle gives such a row
    /// a fiber too, so its browser half loads all the same.
    pub fn not_running(&self) -> Vec<ActivationRecord> {
        let notes = self.1.lock().expect("live rows poisoned");
        let mut records: Vec<_> = notes.values().map(|note| note.record.clone()).collect();
        records.sort_by(|a, b| a.id.cmp(&b.id));
        records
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
        self.end_failed(&[]).await;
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

/// What a [`LiveLoader::on_reconciled`] listener receives.
#[derive(Debug, Clone)]
pub struct Reconciled {
    /// Module names of the rows this reconcile mounted, disposed, or left
    /// switched on without running for the first time, each once.
    pub names: Vec<String>,
    /// The complete composed entry list the reconcile applied.
    pub composed: Vec<Value>,
}

type ReconciledListener = Arc<dyn Fn(Reconciled) + Send + Sync>;
type RemountedListener =
    Arc<dyn Fn(Context) -> dsh_prelude::futures::future::BoxFuture<'static, ()> + Send + Sync>;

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
    /// Held for a whole reconcile. Callers with their own reload locks (the
    /// plugin manager and the profile watcher) still share this loader, so
    /// two reconciles would otherwise both mount a row neither saw running.
    exclusive: Arc<Mutex<()>>,
    /// Whether the plugin worker ended and its rows still have to be mounted
    /// in a new one.
    worker_ended: Arc<std::sync::atomic::AtomicBool>,
    /// Ids of the rows the last [`Self::reconcile`] had to run.
    wanted: Arc<RwLock<HashSet<String>>>,
    /// The entry list in force, for [`Self::restart`].
    applied: Arc<RwLock<Arc<Vec<Value>>>>,
    reconciled: Arc<RwLock<Vec<ReconciledListener>>>,
    remounted: Arc<RwLock<Vec<RemountedListener>>>,
    /// What the worker knows of these rows. A preset's realm publishes none:
    /// its rows are not the profile's.
    facts: Option<Arc<LoaderEntryFacts>>,
}

impl LiveLoader {
    /// The running rows, without the loader's context.
    pub fn rows(&self) -> LiveRows {
        self.rows.clone()
    }

    /// Call `listener` after every reconcile that applied an entry list. The
    /// reconcile returns only after the listener has; it runs on a blocking
    /// thread and may read files.
    ///
    /// @param listener Receives the rows that changed and the applied list.
    pub fn on_reconciled(&self, listener: impl Fn(Reconciled) + Send + Sync + 'static) {
        self.reconciled
            .write()
            .expect("reconcile listeners poisoned")
            .push(Arc::new(listener));
    }

    /// Call `listener` when these rows run again in a new worker, before the
    /// open chats are announced to it: what other loaders ran in the ended
    /// worker, such as the rows of presets, has to be back by then.
    ///
    /// @param listener Receives this loader's context.
    pub fn on_remounted(
        &self,
        listener: impl Fn(Context) -> dsh_prelude::futures::future::BoxFuture<'static, ()> + Send + Sync + 'static,
    ) {
        self.remounted.write().expect("remount listeners poisoned").push(Arc::new(listener));
    }

    async fn notify_reconciled(&self, names: HashSet<String>, composed: Option<Vec<Value>>) {
        let Some(composed) = composed else { return };
        let listeners = self
            .reconciled
            .read()
            .expect("reconcile listeners poisoned")
            .clone();
        let mut names: Vec<String> = names.into_iter().collect();
        names.sort();
        let change = Reconciled { names, composed };
        let run = dsh_prelude::tokio::task::spawn_blocking(move || {
            for listener in listeners {
                listener(change.clone());
            }
        });
        if let Err(error) = run.await {
            tracing::warn!(%error, "a profile reload listener failed");
        }
    }

    /// The plugin worker ended with all its rows registered. The next
    /// [`Self::reconcile`] mounts them again, in a new worker. Native rows that
    /// use their services keep running: the rest of the app holds the services
    /// those provide, and would go on with the old ones.
    ///
    /// @returns Whether this is news: disposing the rows writes to the ended
    /// worker, which reports the same exit again.
    pub fn worker_exited(&self) -> bool {
        !self.worker_ended.swap(true, std::sync::atomic::Ordering::SeqCst)
    }

    /// Whether the last [`Self::reconcile`] had to run this row. While one is
    /// at work, a row it is mounting is neither running nor failed yet.
    pub fn wants(&self, id: &str) -> bool {
        self.wanted.read().expect("wanted rows poisoned").contains(id)
    }

    /// Dispose the rows that ran in the ended worker, newest first.
    async fn dispose_worker_rows(&self) -> Vec<String> {
        let mut disposed = Vec::new();
        for row in self.rows.activations().into_iter().rev() {
            if matches!(row.kind, ActivationKind::Legacy { .. }) && self.rows.dispose(&row.id).await {
                self.loader.update(&row.id, |entry| entry.fiber_live = false);
                disposed.push(row.id);
            }
        }
        disposed
    }

    /// Ids of the rows with a running activation group.
    pub fn running(&self) -> Vec<String> {
        self.rows.ids()
    }

    /// End a running row and start it again with the entry list in force, as
    /// rc.4's `Fiber.restart` does. Rows that use its services follow.
    ///
    /// @param id The row's own id.
    /// @returns An error when the row does not run, or does not start again.
    pub async fn restart(&self, id: &str) -> Result<()> {
        let entries = self.applied.read().expect("applied entries poisoned").clone();
        dsh_prelude::anyhow::ensure!(self.rows.dispose(id).await, "{id} is not running");
        self.loader.update(id, |entry| entry.fiber_live = false);
        self.reconcile(entries.to_vec()).await?;
        let failure = self.loader.entries().into_iter().find(|entry| entry.patch_id == id && !entry.fiber_live);
        match failure {
            Some(entry) => Err(anyhow!(entry.failure_diagnostic.unwrap_or_else(|| format!("{id} waits for a service")))),
            None => Ok(()),
        }
    }

    /// Apply the complete composed entry list.
    ///
    /// @param entries The composed profile rows, as activation received them.
    /// @returns The rows added and removed, and those that failed to mount.
    pub async fn reconcile(&self, entries: Vec<Value>) -> Result<LiveChange> {
        let _exclusive = self.exclusive.lock().await;
        let observed = !self
            .reconciled
            .read()
            .expect("reconcile listeners poisoned")
            .is_empty();
        let composed = observed.then(|| entries.clone());
        if self.facts.is_some() {
            *self.applied.write().expect("applied entries poisoned") = Arc::new(entries.clone());
        }
        let before = self.rows.activations();
        let not_running = self.rows.not_running();
        let rows: Vec<Row> = entries
            .into_iter()
            .map(|value| Row::parse(value, self.namespace, &self.base_scope.isolation_realms))
            .collect::<Result<_>>()?;
        let mut ids = HashSet::new();
        for row in &rows {
            row.validate_ids(&mut ids)?;
        }
        if let Some(facts) = &self.facts {
            *facts.configs.write().expect("loader configs poisoned") = collect_loader_configs(&rows);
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
        let restarting = self.worker_ended.load(std::sync::atomic::Ordering::SeqCst);
        if restarting {
            change.reloaded = self.dispose_worker_rows().await;
            self.rows.forget_all_failures().await;
            // An exit reported from here on is another one.
            self.worker_ended.store(false, std::sync::atomic::Ordering::SeqCst);
            // A preset's rows come back between the profile's and the end.
            if self.facts.is_some() {
                self.bridge.begin_remount().await;
            }
        }
        let mut wanted = Vec::new();
        // Composed rows whose `disabled` holds: they stay listed as disabled,
        // as rows disabled at boot are.
        let mut disabled = Vec::new();
        let mut undecided = Vec::new();
        for row in leaves {
            let mut scope = self.base_scope.clone();
            scope.merge_context(&self.context);
            scope.isolation_realms.clone_from(&row.realms);
            match self.facade.resolve_disabled(row.disabled.as_ref(), &scope).await {
                Ok(true) => disabled.push((row.id.clone(), row.name.clone())),
                Ok(false) => wanted.push((row, scope)),
                Err(error) => {
                    change.warnings.push(row.diagnostic(error.to_string()));
                    undecided.push(row.id);
                }
            }
        }
        let wanted_ids: HashSet<String> = wanted.iter().map(|(row, _)| row.id.clone()).collect();
        self.rows.end_failed(&wanted).await;
        self.rows.forget_failures(&wanted_ids);
        self.wanted.write().expect("wanted rows poisoned").clone_from(&wanted_ids);
        self.commit_edits(&wanted).await;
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
                    if !disabled.iter().any(|(disabled_id, _)| *disabled_id == id) {
                        self.loader.remove(&id);
                    }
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
        // A row the profile no longer composes that is off, failed or still
        // waits runs nowhere, so the drop above never saw it: it leaves the
        // list here.
        let still_composed: HashSet<&String> =
            wanted_ids.iter().chain(disabled.iter().map(|(id, _)| id)).chain(&undecided).collect();
        for entry in self.loader.entries() {
            if !entry.fiber_live && !entry.is_tree && !still_composed.contains(&entry.id) {
                self.loader.remove(&entry.id);
            }
        }
        let listed: HashSet<String> =
            self.loader.entries().into_iter().map(|entry| entry.id).collect();
        for (id, name) in disabled {
            if listed.contains(&id) {
                self.loader.update(&id, |entry| {
                    entry.fiber_live = false;
                    entry.disabled = true;
                    entry.failure_diagnostic = None;
                    entry.pending = None;
                });
            } else {
                self.loader.upsert(LoaderEntrySnapshot {
                    id: id.clone(),
                    patch_id: id,
                    name,
                    is_tree: false,
                    fiber_live: false,
                    disabled: true,
                    failure_diagnostic: None,
                    pending: None,
                    realms: BTreeMap::new(),
                });
            }
        }
        // Rows consuming a service that stopped are disposed with it; they
        // remount below once a provider returns. After the worker ended, its
        // services are about to return.
        while !restarting {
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
                            realms: row.realms.clone(),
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
                        realms: row.realms.clone(),
                    });
                    waiting.push((row, scope, resolved.kind()));
                    continue;
                }
                let needs = row.needs(&resolved, &scope);
                let mount_started = std::time::Instant::now();
                let Mounted { result: mounted, kind, failed } =
                    mount_row(&row, resolved, scope, &self.context, &self.facade, &self.loader, &self.registry, self.bridge.as_ref())
                        .await;
                tracing::debug!(
                    row = %row.id,
                    elapsed_ms = mount_started.elapsed().as_millis(),
                    "loader row mounted"
                );
                match mounted {
                    Ok(runtime) => {
                        progress = true;
                        self.rows.insert(&row, kind, runtime, needs);
                        self.loader.upsert(LoaderEntrySnapshot {
                            id: row.id.clone(),
                            patch_id: row.id.clone(),
                            name: row.name.clone(),
                            is_tree: false,
                            fiber_live: true,
                            disabled: false,
                            failure_diagnostic: None,
                            pending: None,
                            realms: row.realms.clone(),
                        });
                        change.added.push(row.id);
                    }
                    Err(error) => {
                        self.rows.note_failure(&row, kind, true, failed);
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
                            realms: row.realms.clone(),
                        });
                        change.warnings.push(row.diagnostic(format!("{error:#}")));
                    }
                }
            }
            if !progress || waiting.is_empty() {
                for (row, _, kind) in waiting {
                    if self.rows.reported(&row).is_none() {
                        self.rows.note_failure(&row, kind, false, None);
                        change
                            .warnings
                            .push(row.diagnostic("missing required services"));
                    }
                }
                break;
            }
            pending = waiting.into_iter().map(|(row, scope, _)| (row, scope)).collect();
        }
        if restarting && self.facts.is_some() {
            let listeners = self.remounted.read().expect("remount listeners poisoned").clone();
            for listener in listeners {
                listener(self.context.clone()).await;
            }
            self.bridge.finish_remount().await;
        }
        let disposed = change
            .removed
            .iter()
            .chain(&change.reloaded)
            .chain(&change.stopped)
            .filter_map(|id| before.iter().find(|record| &record.id == id));
        let after = self.rows.activations();
        let mounted = change
            .added
            .iter()
            .filter_map(|id| after.iter().find(|record| &record.id == id));
        let still = self.rows.not_running();
        let failed_or_retried = not_running
            .iter()
            .filter(|record| !still.contains(record))
            .chain(still.iter().filter(|record| !not_running.contains(record)));
        let names = disposed
            .chain(mounted)
            .chain(failed_or_retried)
            .map(|record| record.name.clone())
            .collect();
        if let Some(facts) = &self.facts {
            facts.publish(self.bridge.as_ref(), true).await;
        }
        self.notify_reconciled(names, composed).await;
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
    let applied = match bridge_lifetime {
        BridgeProviderLifetime::Owned => entries.clone(),
        BridgeProviderLifetime::Shared => Vec::new(),
    };
    let rows: Vec<Row> = entries
        .into_iter()
        .map(|value| Row::parse(value, namespace, &base_scope.isolation_realms))
        .collect::<Result<_>>()?;
    let mut ids = HashSet::new();
    for row in &rows {
        row.validate_ids(&mut ids)?;
    }
    let owned = matches!(bridge_lifetime, BridgeProviderLifetime::Owned);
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
    let facts = Arc::new(LoaderEntryFacts {
        configs: RwLock::new(collect_loader_configs(&rows)),
        loader: loader_service.clone(),
        started: AtomicBool::new(false),
    });
    bridge.add_host_service_handler(facts.clone());
    let live = LiveLoader {
        rows: live_rows.clone(),
        registry: registry.clone(),
        bridge: bridge.clone(),
        facade: facade.clone(),
        base_scope: base_scope.clone(),
        context: context.clone(),
        loader: loader_service.clone(),
        namespace,
        exclusive: Arc::new(Mutex::new(())),
        worker_ended: Arc::default(),
        wanted: Arc::default(),
        applied: Arc::new(RwLock::new(Arc::new(applied))),
        reconciled: Arc::default(),
        remounted: Arc::default(),
        facts: owned.then(|| facts.clone()),
    };
    if owned {
        bridge.add_host_service_handler(Arc::new(RowRestart(runtime.weak_services())));
    }
    if owned && let Err(error) = context.provide(STARTING_LOADER_SERVICE_KEY, Arc::new(StartingLoader(live.clone()))) {
        runtime.shutdown().await;
        return Err(error.into());
    }
    let mut ahead = if owned { load_ahead(&rows, registry, &bridge) } else { HashMap::new() };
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
    let mut after_app = Vec::new();
    let mut app_started = false;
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
                None => match resolve_or_take(&row, ahead.remove(&row.id), registry, bridge.as_ref()).await {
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
            // The original loads an installed plugin while the app's services
            // come up, so what the plugin reads a moment after its start is
            // there. Here a plugin loads much faster than that, so a profile
            // starts it after the app's own rows.
            if owned
                && !app_started
                && matches!(&resolved, Resolved::Legacy(module, ..) if !may_skip_activation(&row.name, &module.specifier))
            {
                after_app.push(Pending {
                    row,
                    resolved: Some(resolved),
                    disabled,
                });
                continue;
            }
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
            let (result, kind, failed) = match resolved {
                Resolved::Group => {
                    waiting.extend(
                        row.children
                            .take()
                            .expect("group row")
                            .into_iter()
                            .map(Pending::from),
                    );
                    (Ok(()), ActivationKind::Group, None)
                }
                resolved => {
                    let needs = row.needs(&resolved, &scope);
                    let Mounted { result, kind, failed } =
                        mount_row(&row, resolved, scope, context, &facade, &loader_service, registry, bridge.as_ref()).await;
                    (result.map(|child| live_rows.insert(&row, kind.clone(), child, needs)), kind, failed)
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
                    live_rows.note_failure(&row, kind, true, failed);
                    let message = format!("{error:#}");
                    loader_service.mark_failure(&row.id, &message);
                    warnings.push(row.diagnostic(message));
                }
            }
        }
        if !progress {
            if !after_app.is_empty() {
                app_started = true;
                for item in &deferred {
                    if let Some(Resolved::Native(factory)) = &item.resolved {
                        factory.declare(&item.row.config, context);
                    }
                }
                after_app.append(&mut waiting);
                pending = std::mem::take(&mut after_app);
                continue;
            }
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
                live_rows.note_failure(&item.row, resolved.kind(), false, None);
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
    if owned {
        facts.publish(bridge.as_ref(), false).await;
    }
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
    fn both_declared_and_resolved_packages_must_be_official_to_skip_activation() {
        let official = "@deepseek-ai/fixture";
        let entry = "file:///app/node_modules/@deepseek-ai/fixture/lib/index.js";
        assert!(may_skip_activation(official, entry));
        for foreign in [
            "third-party",
            "@deepseek-ai-lookalike/fixture",
            "@deepseek-ai/fixture/node_modules/third-party/index.js",
            "/app/not_node_modules/@deepseek-ai/fixture/index.js",
            "/app/node_modules/@deepseek-ai/fixture/node_modules/third-party/index.js",
            "file:///app/node_modules/@deepseek-ai/fixture/../../other/index.js",
            "@deepseek-ai/fixture/%2e%2e/foreign",
            "./node_modules/@deepseek-ai/fixture/index.js",
        ] {
            assert!(!may_skip_activation(foreign, entry), "{foreign}");
            assert!(!may_skip_activation(official, foreign), "{foreign}");
        }
    }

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
            realms: BTreeMap::new(),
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
        let heard = Arc::new(RwLock::new(Vec::new()));
        boot.live.on_reconciled({
            let heard = heard.clone();
            move |change| heard.write().unwrap().push((change.names, change.composed.len()))
        });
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
        assert_eq!(std::mem::take(&mut *heard.write().unwrap()), [(vec!["use".to_owned()], 2)]);
        let names = boot.live.rows().activations().into_iter().map(|row| row.name);
        assert_eq!(names.collect::<Vec<_>>(), ["provide", "use"]);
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
        assert_eq!(
            std::mem::take(&mut *heard.write().unwrap()),
            [(vec!["provide".to_owned(), "use".to_owned()], 2)]
        );
        assert!(boot.live.running().is_empty());
        // The disabled row stays listed, disabled, so the inventory can
        // still switch it back on; a removed row leaves the list.
        let listed = |id: &str| boot.live.loader.entries().into_iter().find(|entry| entry.id == id);
        assert!(listed("provide").is_some_and(|entry| entry.disabled && !entry.fiber_live));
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
        assert!(listed("use").is_none());
        assert!(listed("provide").is_some_and(|entry| !entry.disabled && entry.fiber_live));
        assert!(boot.runtime.has("data"));
        // A row switched off and then dropped from the profile leaves the list.
        boot.live.reconcile(vec![json!({"id":"provide", "name":"provide", "disabled": true})]).await.unwrap();
        assert!(listed("provide").is_some_and(|entry| entry.disabled));
        boot.live.reconcile(Vec::new()).await.unwrap();
        assert!(listed("provide").is_none());
        boot.runtime.shutdown().await;
        assert!(boot.live.running().is_empty());
    }

    /// Fails until its switch is on.
    struct FlakyFactory(Arc<std::sync::atomic::AtomicBool>);

    impl NativeFactory for FlakyFactory {
        fn required_services(&self) -> &[String] {
            &[]
        }
        fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
            dsh_prelude::anyhow::ensure!(self.0.load(std::sync::atomic::Ordering::SeqCst), "not yet");
            Ok(Arc::new(Provider))
        }
    }

    #[tokio::test]
    async fn a_row_that_failed_is_tried_again_after_it_was_switched_off() {
        let works = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut registry = Registry::default();
        registry.register("flaky", Arc::new(FlakyFactory(works.clone()))).unwrap();
        let boot = activate(vec![], &registry, Arc::new(DisabledJsBridge::default()), EvalScope::default(), &[])
            .await
            .unwrap();
        let heard = Arc::new(RwLock::new(Vec::new()));
        boot.live.on_reconciled({
            let heard = heard.clone();
            move |change| heard.write().unwrap().push(change.names)
        });
        let heard = || std::mem::take(&mut *heard.write().unwrap()).concat();
        let not_running = || boot.live.rows().not_running().into_iter().map(|row| row.id).collect::<Vec<_>>();
        let row = |disabled: bool| vec![json!({"id":"flaky", "name":"flaky", "disabled": disabled})];
        assert_eq!(boot.live.reconcile(row(false)).await.unwrap().warnings.len(), 1);
        assert_eq!((not_running(), heard()), (vec!["flaky".to_owned()], vec!["flaky".to_owned()]));
        works.store(true, std::sync::atomic::Ordering::SeqCst);
        // Nothing about the row changed, so it is not tried on every reload.
        assert!(boot.live.reconcile(row(false)).await.unwrap().added.is_empty());
        assert_eq!((not_running().len(), heard().len()), (1, 0));
        boot.live.reconcile(row(true)).await.unwrap();
        assert_eq!((not_running().len(), heard()), (0, vec!["flaky".to_owned()]));
        assert_eq!(boot.live.reconcile(row(false)).await.unwrap().added, ["flaky"]);
        assert!(not_running().is_empty());
        // A failed row that is dropped from the profile leaves the list.
        works.store(false, std::sync::atomic::Ordering::SeqCst);
        boot.live.reconcile(row(true)).await.unwrap();
        boot.live.reconcile(row(false)).await.unwrap();
        let listed = || boot.live.loader.entries().into_iter().map(|entry| entry.id).collect::<Vec<_>>();
        assert_eq!((not_running(), listed()), (vec!["flaky".to_owned()], vec!["flaky".to_owned()]));
        boot.live.reconcile(vec![]).await.unwrap();
        assert_eq!((not_running(), listed()), (vec![], vec![]));
        boot.runtime.shutdown().await;
    }

    /// Notes what the loader says about its row while the row is mounted:
    /// running, failed, wanted.
    #[derive(Default)]
    struct LooksAtItself(Arc<(std::sync::OnceLock<LiveLoader>, RwLock<Vec<[bool; 3]>>)>);

    impl NativeFactory for LooksAtItself {
        fn required_services(&self) -> &[String] {
            &[]
        }
        fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
            let live = self.0.0.get().expect("the loader is known");
            let failed = live.rows().not_running().iter().any(|row| row.id == "looks");
            self.0.1.write().unwrap().push([live.rows().ids().contains(&"looks".to_owned()), failed, live.wants("looks")]);
            Ok(Arc::new(Provider))
        }
    }

    /// A plugin that ends the worker while it is mounted there is known by this.
    #[tokio::test]
    async fn a_row_is_wanted_while_it_is_mounted_and_neither_running_nor_failed() {
        let factory = LooksAtItself::default();
        let seen = factory.0.clone();
        let mut registry = Registry::default();
        registry.register("looks", Arc::new(factory)).unwrap();
        let boot = activate(vec![], &registry, Arc::new(DisabledJsBridge::default()), EvalScope::default(), &[])
            .await
            .unwrap();
        assert!(seen.0.set(boot.live.clone()).is_ok());
        assert!(!boot.live.wants("looks"));
        boot.live.reconcile(vec![json!({"id":"looks", "name":"looks"})]).await.unwrap();
        assert_eq!(*seen.1.read().unwrap(), [[false, false, true]]);
        boot.live.reconcile(vec![]).await.unwrap();
        assert!(!boot.live.wants("looks"));
        boot.runtime.shutdown().await;
    }

    #[tokio::test]
    async fn worker_rows_run_again_and_native_ones_that_use_them_stay() {
        let mut registry = Registry::default();
        registry.register("provide", Arc::new(Factory)).unwrap();
        registry
            .register("consume", Arc::new(InjectedConsumerFactory { required: vec!["data".into()] }))
            .unwrap();
        let entries = vec![json!({"id":"provide", "name":"provide"}), json!({"id":"consume", "name":"consume"})];
        let boot = activate(entries.clone(), &registry, Arc::new(DisabledJsBridge::default()), EvalScope::default(), &[])
            .await
            .unwrap();
        assert_eq!(boot.live.running(), ["provide", "consume"]);
        // As the plugin worker left it: one row ran there and it ended.
        boot.live.rows.0.lock().unwrap()[0].kind =
            ActivationKind::Legacy { specifier: "provide".into(), base_url: None };
        assert!(boot.live.worker_exited());
        assert!(!boot.live.worker_exited(), "the same exit, reported again");
        let change = boot.live.reconcile(entries.clone()).await.unwrap();
        assert_eq!((change.reloaded, change.added), (vec!["provide".to_owned()], vec!["provide".to_owned()]));
        assert!(change.stopped.is_empty(), "a native row that uses its service keeps running");
        assert_eq!(boot.live.running(), ["consume", "provide"]);
        assert!(boot.live.wants("provide") && !boot.live.wants("a preset's row"));
        // The next reload has nothing left to restart.
        assert!(boot.live.reconcile(entries).await.unwrap().added.is_empty());
        assert!(boot.live.worker_exited());
        boot.runtime.shutdown().await;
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

    /// rc.4's connectors list the MCP server rows when they start and again on
    /// a reload. Here the later rows have not started yet at that moment.
    #[tokio::test]
    async fn a_plugin_that_lists_rows_while_they_start_reads_them_again() {
        use dsh_cordis::js_bridge::{EvalValue, NodeJsBridge};

        struct Resolver(String);

        impl LegacyResolver for Resolver {
            fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
                Ok(Some(LegacyModule { specifier: name.to_owned(), base_url: Some(self.0.clone()) }))
            }
        }

        let dir = std::env::temp_dir().join(format!("dsh-loader-early-rows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (file, source) in [
            (
                "watch.mjs",
                "export function apply(ctx) {
                  const read = () => { globalThis.seen.push([...ctx.loader.entries()].filter((entry) => entry.options.id === 'late').map((entry) => entry.fiber?.state ?? null)); };
                  globalThis.seen = [];
                  read();
                  ctx.on('app-boot/config-reload', read);
                }",
            ),
            ("late.mjs", "export function apply() {}"),
        ] {
            std::fs::write(dir.join(file), source).unwrap();
        }
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Resolver(dir.to_string_lossy().into_owned())));
        let bridge = Arc::new(NodeJsBridge::default());
        let boot = activate(
            vec![json!({"id":"watch", "name":"./watch.mjs"}), json!({"id":"late", "name":"./late.mjs"})],
            &registry,
            bridge.clone(),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        let seen = bridge.eval_expression("globalThis.seen", &EvalScope::default()).await.unwrap();
        assert_eq!(seen, EvalValue::Value(json!([[null], [2]])));
        boot.runtime.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// dsh-deltabox switches the app's shell off and brings its own. The
    /// native Bash tool cannot run a shell of a plugin.
    #[tokio::test]
    async fn a_row_runs_the_originals_module_when_a_plugin_replaces_its_service() {
        use dsh_cordis::js_bridge::{JsServiceValue, NodeJsBridge};

        struct Resolver(String);

        impl LegacyResolver for Resolver {
            fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
                let specifier = if name == "tool" { "./tool.mjs" } else { name };
                Ok(specifier.starts_with("./").then(|| LegacyModule { specifier: specifier.to_owned(), base_url: Some(self.0.clone()) }))
            }
        }

        struct NativeShell;
        struct Tool(Vec<String>);

        #[async_trait]
        impl Plugin for NativeShell {
            fn name(&self) -> &'static str {
                "shell"
            }
            async fn apply(&self, ctx: &Context) -> Result<()> {
                Ok(ctx.provide("shell", Arc::new(NativeShell))?)
            }
        }

        struct NativeTool;

        #[async_trait]
        impl Plugin for NativeTool {
            fn name(&self) -> &'static str {
                "tool"
            }
            async fn apply(&self, ctx: &Context) -> Result<()> {
                ctx.get::<NativeShell>("shell").ok_or_else(|| anyhow!("missing required service shell"))?;
                Ok(ctx.provide("ran", Arc::new(JsServiceValue(json!("native"))))?)
            }
        }

        impl NativeFactory for Tool {
            fn required_services(&self) -> &[String] {
                &self.0
            }
            fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
                Ok(Arc::new(NativeTool))
            }
        }

        struct ShellFactory;

        impl NativeFactory for ShellFactory {
            fn required_services(&self) -> &[String] {
                &[]
            }
            fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
                Ok(Arc::new(NativeShell))
            }
        }

        let dir = std::env::temp_dir().join(format!("dsh-loader-own-shell-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (file, source) in [
            ("own.mjs", "export function apply(ctx) { ctx.provide('shell', { run: () => 'of the plugin' }); }\n"),
            ("tool.mjs", "export const inject = ['shell'];\nexport function apply(ctx) { ctx.provide('ran', [ctx.shell.run()]); }\n"),
        ] {
            std::fs::write(dir.join(file), source).unwrap();
        }
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Resolver(dir.to_string_lossy().into_owned())));
        registry.register("shell", Arc::new(ShellFactory)).unwrap();
        registry.register("tool", Arc::new(Tool(vec!["shell".into()]))).unwrap();
        for (provider, ran) in [("shell", json!("native")), ("./own.mjs", json!(["of the plugin"]))] {
            let boot = activate(
                vec![json!({"id":"tool", "name":"tool"}), json!({"id":"provider", "name":provider})],
                &registry,
                Arc::new(NodeJsBridge::default()),
                EvalScope::default(),
                &[],
            )
            .await
            .unwrap();
            assert_eq!(boot.active, ["provider", "tool"], "{provider}: {:?}", boot.warnings);
            assert_eq!(boot.runtime.get_str::<JsServiceValue>("ran").unwrap().0, ran);
            boot.runtime.shutdown().await;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A row that waits for a service of a plugin starts with the settings that
    /// plugin gives it.
    #[tokio::test]
    async fn a_plugin_changes_the_settings_a_native_row_starts_with() {
        use dsh_cordis::js_bridge::{JsServiceValue, NodeJsBridge};

        struct Resolver(String);

        impl LegacyResolver for Resolver {
            fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
                Ok(name.starts_with("./").then(|| LegacyModule { specifier: name.to_owned(), base_url: Some(self.0.clone()) }))
            }
        }

        struct Row(Value);

        #[async_trait]
        impl Plugin for Row {
            fn name(&self) -> &'static str {
                "row"
            }
            async fn apply(&self, ctx: &Context) -> Result<()> {
                Ok(ctx.provide("ran", Arc::new(JsServiceValue(self.0.clone())))?)
            }
        }

        struct RowFactory(Vec<String>, bool);

        impl NativeFactory for RowFactory {
            fn required_services(&self) -> &[String] {
                &self.0
            }
            fn defers_config_interpolation(&self) -> bool {
                self.1
            }
            fn create(&self, config: Value) -> Result<Arc<dyn Plugin>> {
                Ok(Arc::new(Row(config)))
            }
        }

        let dir = std::env::temp_dir().join(format!("dsh-loader-row-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("gate.mjs"),
            r#"export function apply(ctx) {
  ctx.on('internal/config', (fiber, next) => fiber.entry.options.id === 'row' ? { ...next(), by: 'gate' } : next(), { global: true });
  ctx.provide('gate', {});
}
"#,
        )
        .unwrap();
        for (defers, sum) in [(false, json!(3)), (true, json!({ "__jsExpr": "1 + 2" }))] {
            let mut registry = Registry::default();
            registry.set_legacy_resolver(Arc::new(Resolver(dir.to_string_lossy().into_owned())));
            registry.register("row", Arc::new(RowFactory(vec!["gate".into()], defers))).unwrap();
            let boot = activate(
                vec![json!({ "id": "row", "name": "row", "config": { "sum": { "__jsExpr": "1 + 2" } } }), json!({ "id": "gate", "name": "./gate.mjs" })],
                &registry,
                Arc::new(NodeJsBridge::default()),
                EvalScope::default(),
                &[],
            )
            .await
            .unwrap();
            assert_eq!(boot.active, ["gate", "row"], "{:?}", boot.warnings);
            assert_eq!(boot.runtime.get_str::<JsServiceValue>("ran").unwrap().0, json!({ "sum": sum, "by": "gate" }));
            boot.runtime.shutdown().await;
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// dsh-plus copies the default preset while it starts, and presets start last.
    #[tokio::test]
    async fn an_installed_plugin_reads_what_a_later_row_declares() {
        use dsh_cordis::js_bridge::{JsServiceValue, NodeJsBridge};

        struct Resolver(String);

        impl LegacyResolver for Resolver {
            fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
                Ok(name.starts_with("./").then(|| LegacyModule { specifier: name.to_owned(), base_url: Some(self.0.clone()) }))
            }
        }

        struct Late;

        #[async_trait]
        impl Plugin for Late {
            fn name(&self) -> &'static str {
                "late"
            }
            async fn apply(&self, _: &Context) -> Result<()> {
                Ok(())
            }
        }

        struct LateFactory;

        impl NativeFactory for LateFactory {
            fn required_services(&self) -> &[String] {
                &[]
            }
            fn requires_settled_host(&self) -> bool {
                true
            }
            fn declare(&self, config: &Value, context: &Context) {
                context.provide("announced", Arc::new(JsServiceValue(config.clone()))).unwrap();
            }
            fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
                Ok(Arc::new(Late))
            }
        }

        let dir = std::env::temp_dir().join(format!("dsh-loader-declared-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("copy.mjs"),
            "export function apply(ctx) { ctx.provide('copied', { of: ctx.get('announced')?.title ?? 'nothing' }); }\n",
        )
        .unwrap();
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Resolver(dir.to_string_lossy().into_owned())));
        registry.register("late", Arc::new(LateFactory)).unwrap();
        let boot = activate(
            vec![json!({ "id": "late", "name": "late", "config": { "title": "Standard" } }), json!({ "id": "copy", "name": "./copy.mjs" })],
            &registry,
            Arc::new(NodeJsBridge::default()),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert_eq!(boot.active, ["copy", "late"], "{:?}", boot.warnings);
        assert_eq!(boot.runtime.get_str::<JsServiceValue>("copied").unwrap().0, json!({ "of": "Standard" }));
        boot.runtime.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn modules_of_the_apps_rows_load_while_an_earlier_row_starts() {
        use dsh_cordis::js_bridge::{JsServiceValue, NodeJsBridge};

        struct Resolver(String);

        impl LegacyResolver for Resolver {
            fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
                let specifier = format!("{}/node_modules/{name}/index.mjs", self.0);
                Ok(Some(LegacyModule { specifier, base_url: Some(self.0.clone()) }))
            }
        }

        let dir = std::env::temp_dir().join(format!("dsh-loader-ahead-{}", std::process::id()));
        for (package, source) in [
            (
                "@deepseek-ai/first",
                "export async function apply(ctx) {\n  for (let i = 0; i < 500 && !globalThis.last; i += 1) await new Promise((next) => setTimeout(next, 10));\n  ctx.provide('loaded', [globalThis.last, globalThis.off, globalThis.installed].map(Boolean));\n}\n",
            ),
            ("@deepseek-ai/broken", "throw new Error('cannot load');\n"),
            ("@deepseek-ai/off", "globalThis.off = true;\nexport function apply() {}\n"),
            ("someone/installed", "globalThis.installed = true;\nexport function apply() {}\n"),
            ("@deepseek-ai/last", "globalThis.last = true;\nexport function apply() {}\n"),
        ] {
            let folder = dir.join("node_modules").join(package);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("index.mjs"), source).unwrap();
        }
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Resolver(dir.to_string_lossy().into_owned())));
        let boot = activate(
            vec![
                json!({"id":"first", "name":"@deepseek-ai/first"}),
                json!({"id":"broken", "name":"@deepseek-ai/broken"}),
                json!({"id":"off", "name":"@deepseek-ai/off", "disabled":true}),
                json!({"id":"installed", "name":"someone/installed"}),
                json!({"id":"last", "name":"@deepseek-ai/last"}),
            ],
            &registry,
            Arc::new(NodeJsBridge::default()),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert_eq!(boot.runtime.get_str::<JsServiceValue>("loaded").unwrap().0, json!([true, false, false]));
        assert_eq!(boot.active, ["first", "last", "installed"]);
        assert_eq!(boot.warnings.len(), 1);
        assert!(boot.warnings[0].id == "broken" && boot.warnings[0].message.contains("cannot load"));
        boot.runtime.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The workbench plugin declares `webServer` alone and reads `shell` while
    /// it starts. dsh-sub2api declares nothing and reads `tools` a moment later.
    /// The original has both by then and a first pass does not.
    #[tokio::test]
    async fn installed_plugins_start_after_the_rows_of_the_app() {
        use dsh_cordis::js_bridge::{JsServiceValue, NodeJsBridge};

        struct Resolver(String);

        impl LegacyResolver for Resolver {
            fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
                Ok(name.starts_with("./").then(|| LegacyModule { specifier: name.to_owned(), base_url: Some(self.0.clone()) }))
            }
        }

        struct Service(&'static str);

        #[async_trait]
        impl Plugin for Service {
            fn name(&self) -> &'static str {
                self.0
            }
            async fn apply(&self, ctx: &Context) -> Result<()> {
                ctx.provide(self.0, Arc::new(1_u32))?;
                Ok(())
            }
        }

        struct ServiceFactory(&'static str, Vec<String>);

        impl NativeFactory for ServiceFactory {
            fn required_services(&self) -> &[String] {
                &self.1
            }
            fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
                Ok(Arc::new(Service(self.0)))
            }
        }

        let dir = std::env::temp_dir().join(format!("dsh-loader-installed-last-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (file, source) in [
            ("routes.mjs", "export const inject = ['webServer'];\nexport function apply(ctx) { ctx.provide('routes', [ctx.get('later') !== undefined]); }\n"),
            ("plain.mjs", "export function apply(ctx) { ctx.provide('plain', [ctx.get('later') !== undefined]); }\n"),
        ] {
            std::fs::write(dir.join(file), source).unwrap();
        }
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Resolver(dir.to_string_lossy().into_owned())));
        registry.register("provide", Arc::new(Factory)).unwrap();
        registry.register("later", Arc::new(ServiceFactory("later", vec!["data".into()]))).unwrap();
        registry.register("web", Arc::new(ServiceFactory("webServer", vec![]))).unwrap();
        let boot = activate(
            vec![
                json!({"id":"web", "name":"web"}),
                json!({"id":"routes", "name":"./routes.mjs"}),
                json!({"id":"plain", "name":"./plain.mjs"}),
                json!({"id":"needs-routes", "name":"group", "group":true, "config":[], "inject":["routes"]}),
                json!({"id":"later", "name":"later"}),
                json!({"id":"provide", "name":"provide"}),
            ],
            &registry,
            Arc::new(NodeJsBridge::default()),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        assert_eq!(boot.active, ["web", "provide", "later", "routes", "plain", "needs-routes"]);
        assert_eq!(boot.runtime.get_str::<JsServiceValue>("routes").unwrap().0, json!([true]));
        assert_eq!(boot.runtime.get_str::<JsServiceValue>("plain").unwrap().0, json!([true]));
        boot.runtime.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn plugins_see_the_settled_rows_of_the_profile() {
        use dsh_cordis::js_bridge::{EvalValue, NodeJsBridge};

        struct Resolver(String);

        impl LegacyResolver for Resolver {
            fn resolve(&self, _: &str, name: &str) -> Result<Option<LegacyModule>> {
                Ok(Some(LegacyModule { specifier: name.to_owned(), base_url: Some(self.0.clone()) }))
            }
        }

        let dir = std::env::temp_dir().join(format!("dsh-loader-settled-rows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (file, source) in [
            ("watch.mjs", "export function apply(ctx) { globalThis.reloads = 0; ctx.on('app-boot/config-reload', () => { globalThis.reloads += 1; }); }"),
            ("server.mjs", "export const name = 'short-name';\nexport function apply() {}"),
            ("broken.mjs", "export function apply() { throw new Error('no such command'); }"),
        ] {
            std::fs::write(dir.join(file), source).unwrap();
        }
        let mut registry = Registry::default();
        registry.set_legacy_resolver(Arc::new(Resolver(dir.to_string_lossy().into_owned())));
        let bridge = Arc::new(NodeJsBridge::default());
        let watch = json!({"id":"watch", "name":"./watch.mjs"});
        let server = |id: &str, disabled: bool| {
            json!({"id":id, "name":"./server.mjs", "disabled":disabled, "config":{"serverName":id, "token":{"__jsExpr":"1 + 1"}}})
        };
        let boot = activate(
            vec![watch.clone(), server("on", false), server("off", true)],
            &registry,
            bridge.clone(),
            EvalScope::default(),
            &[],
        )
        .await
        .unwrap();
        let listed = || async {
            let script = "({ reloads: globalThis.reloads, rows: [...ctx.loader.entries()].slice(1).map((entry) => \
                [entry.options.id, entry.options.name, entry.disabled, entry.fiber?.state ?? null, entry.options.config?.serverName ?? null, entry.options.config?.token ?? null]) })";
            match bridge.eval_expression(script, &EvalScope::default()).await.unwrap() {
                EvalValue::Value(value) => value,
                other => panic!("{other:?}"),
            }
        };
        let token = json!({"__jsExpr":"1 + 1"});
        // A row keeps its module name and its raw config, and one that is off is listed.
        assert_eq!(
            listed().await,
            json!({"reloads": 0, "rows": [
                ["on", "./server.mjs", false, 2, "on", token],
                ["off", "./server.mjs", true, null, "off", token],
            ]})
        );
        boot.live
            .reconcile(vec![
                watch,
                server("off", false),
                server("new", false),
                json!({"id":"broken", "name":"./broken.mjs"}),
            ])
            .await
            .unwrap();
        // The removed row is gone, the others are as the reload left them.
        assert_eq!(
            listed().await,
            json!({"reloads": 1, "rows": [
                ["off", "./server.mjs", false, 2, "off", token],
                ["new", "./server.mjs", false, 2, "new", token],
                ["broken", "./broken.mjs", false, 3, null, null],
            ]})
        );
        let reason = bridge
            .eval_expression(
                "[...ctx.loader.entries()].at(-1).fiber.await().then(() => 'started', (error) => error.message)",
                &EvalScope::default(),
            )
            .await
            .unwrap();
        assert_eq!(reason, EvalValue::Value(json!("no such command")));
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
    async fn a_group_starts_its_rows_without_the_group_flag() {
        for disabled in [false, true] {
            let mut registry = Registry::default();
            registry.register("provider", Arc::new(Factory)).unwrap();
            let boot = activate(
                vec![json!({"id": "group", "name": "cordis:group", "disabled": disabled, "config": [
                    {"id": "provider", "name": "provider"}
                ]})],
                &registry,
                Arc::new(DisabledJsBridge::default()),
                EvalScope::default(),
                &[],
            )
            .await
            .unwrap();
            assert_eq!(boot.runtime.get::<u32>("data").is_some(), !disabled);
            boot.runtime.shutdown().await;
        }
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

    /// dsh-agent-connect moves the app's gateway into a realm of its own and
    /// provides the services of that realm from a row that starts later.
    #[tokio::test]
    async fn a_native_row_brings_only_its_own_services_into_its_realm() {
        struct Provides(&'static str);
        #[async_trait]
        impl Plugin for Provides {
            fn name(&self) -> &'static str {
                self.0
            }
            async fn apply(&self, ctx: &Context) -> Result<()> {
                Ok(ctx.provide(self.0, Arc::new(()))?)
            }
        }
        struct Factory(&'static str);
        impl NativeFactory for Factory {
            fn required_services(&self) -> &[String] {
                &[]
            }
            fn create(&self, _: Value) -> Result<Arc<dyn Plugin>> {
                Ok(Arc::new(Provides(self.0)))
            }
        }
        let mut registry = Registry::default();
        registry.register("controller", Arc::new(Factory("controller"))).unwrap();
        registry.register("gateway", Arc::new(Factory("gateway"))).unwrap();
        let rows = vec![
            json!({ "id": "controller", "name": "controller" }),
            json!({ "id": "gateway", "name": "gateway", "isolate": { "controller": "area", "gateway": "area" } }),
        ];
        let bridge = Arc::new(dsh_cordis::js_bridge::DisabledJsBridge::default());
        let booted = activate(rows, &registry, bridge, Default::default(), &[]).await.unwrap();
        let services = booted.runtime.weak_services();
        let has = |name: &str| services.has(name);
        assert!(has("controller") && has("gateway"));
        assert!(has("cordis-js-isolate:@area:gateway"));
        assert!(!has("cordis-js-isolate:@area:controller"));
        let loader = services.get::<LoaderService>("loader").unwrap();
        let rows = loader.entries().iter().map(loader_entry_json).collect::<Vec<_>>();
        assert_eq!(rows[0].get("realms"), None);
        assert_eq!(rows[1]["realms"], json!({ "controller": "@area", "gateway": "@area" }));
        booted.runtime.shutdown().await;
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

    #[test]
    fn the_package_list_row_is_off_until_a_profile_says_true() {
        let config = |name: &str, config: Option<Value>| {
            let mut row = json!({ "id": "row", "name": name });
            if let Some(config) = config {
                row["config"] = config;
            }
            Row::parse(row, 0, &BTreeMap::new()).unwrap().config
        };
        let off = json!({ "enabled": false });
        for given in [
            None,
            Some(json!({})),
            Some(json!({ "enabled": null })),
            Some(json!({ "enabled": false })),
            Some(json!({ "enabled": "true" })),
            Some(json!({ "enabled": { "__jsExpr": "process.env.UNSET" } })),
        ] {
            assert_eq!(config(OPT_IN_ROW, given.clone()), off, "{given:?}");
        }
        let on = json!({ "enabled": true });
        assert_eq!(config(OPT_IN_ROW, Some(on.clone())), on);
        assert_eq!(config("another-row", None), json!({}));
        assert_eq!(config("another-row", Some(json!({ "a": 1 }))), json!({ "a": 1 }));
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
