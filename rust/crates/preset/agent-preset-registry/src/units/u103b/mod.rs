//! Declarative agent preset definitions and retained activation revisions.

use dsh_cordis::{Context, EVENT_PLANE_SERVICE_KEY, EventPlane, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow, ensure},
    async_trait,
    serde::{Deserialize, Serialize},
    serde_json::{Map, Value, json},
    tokio::sync::watch,
};
use std::{
    any::Any,
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

pub const SERVICE: &str = "agentPresets";

#[derive(Debug, Clone, Deserialize)]
pub struct Definition {
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub order: Option<f64>,
    pub plugins: Value,
}

/// A preset as it is registered, with the rows its current revision runs.
pub struct RegisteredPreset {
    pub definition: Definition,
    /// `None` while the preset starts, and when it failed.
    pub rows: Option<Vec<Value>>,
    pub broken: Option<String>,
    /// The routing key of the revision these rows belong to.
    pub key: Option<u64>,
}

fn validate_rows(rows: &Value, at: &str) -> Result<()> {
    let rows = rows.as_array().ok_or_else(|| {
        if at.is_empty() {
            anyhow!("the composition must be a top-level list of plugin rows")
        } else {
            anyhow!("group {at} must hold a list of plugin rows")
        }
    })?;
    for (index, row) in rows.iter().enumerate() {
        let label = format!("{at} row {}", index + 1);
        let label = label.trim_start();
        ensure!(
            row.is_object(),
            "{label} is not a plugin row (expected a map with a \"name\")"
        );
        ensure!(
            row["name"].as_str().is_some_and(|name| !name.is_empty()),
            "{label} names no plugin (a \"name\" string is required)"
        );
        if row["group"] == true {
            validate_rows(&row["config"], label)?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RosterRow {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub broken: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub agent_preset: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub content: String,
}

/// The owning agent runtime provides the scoped Loader mount and parent binding.
#[async_trait]
pub trait PresetMounter: Send + Sync {
    async fn mount(&self, ctx: &Context, definition: &Definition)
    -> Result<Arc<dyn MountedPreset>>;

    /// A routing key for a preset that is mounted later, with
    /// [`Self::mount_reserved`]. `None` where a mount has no key of its own.
    fn reserve(&self) -> Option<u64> {
        None
    }

    async fn mount_reserved(
        &self,
        ctx: &Context,
        definition: &Definition,
        _key: u64,
    ) -> Result<Arc<dyn MountedPreset>> {
        self.mount(ctx, definition).await
    }
}

#[async_trait]
pub trait MountedPreset: Send + Sync {
    async fn diagnostic(&self) -> Option<String>;
    fn bind(&self, agent: &Context) -> Result<()>;
    async fn dispose(&self);

    /// Stable semantic routing key of this mounted revision's scope. Loader
    /// mounts mint one process-unique key and publish it inside the rooted
    /// runtime; non-scoped test mounts may omit it and use registry order.
    fn routing_key(&self) -> Option<u64> {
        None
    }

    /// Type-erased service lookup inside this revision's scoped realm.
    /// Production loader mounts override this; simple test mounts may not
    /// publish inspectable services.
    fn service(&self, _key: &str) -> Option<Arc<dyn Any + Send + Sync>> {
        None
    }

    /// Process-global services accidentally published by the revision. The
    /// oracle refuses such revisions; a mount that cannot inspect its realm
    /// reports none rather than claiming isolation.
    fn leaked_services(&self) -> Vec<String> {
        Vec::new()
    }

    /// Rows of this revision that run now, without groups.
    fn modules(&self) -> Vec<composition::ActiveCompositionModule> {
        Vec::new()
    }

    /// The rows of this revision with their current options, without groups.
    fn rows(&self) -> Vec<Value> {
        Vec::new()
    }

    /// Set options of the row `id` while this revision runs; `null` clears one.
    async fn update_row(&self, id: &str, _options: &Map<String, Value>) -> Result<()> {
        Err(anyhow!("row {id} of this preset cannot be changed"))
    }

    /// The plugin worker ended and a new one has the app's own rows. Mount the
    /// rows of this revision that ran in it again, under the same routing key,
    /// so that the chats bound to this revision have them back.
    async fn worker_restarted(&self) {}
}

#[derive(Default)]
struct Usage {
    retired: bool,
    consumers: usize,
}

struct Revision {
    key: u64,
    preset_id: String,
    mount: Arc<dyn MountedPreset>,
    usage: Mutex<Usage>,
    owner: std::sync::Weak<AgentPresetRegistry>,
}

impl Revision {
    fn retain(&self) -> bool {
        let mut usage = self.usage.lock().unwrap();
        if usage.retired {
            return false;
        }
        usage.consumers += 1;
        true
    }

    /// Retain through exact parent inheritance. A retired revision remains a
    /// valid inheritance source while at least one inherited or direct binding
    /// still uses it; only a fully collectable revision is unavailable.
    fn retain_inherited(&self) -> bool {
        let mut usage = self.usage.lock().unwrap();
        if usage.retired && usage.consumers == 0 {
            return false;
        }
        usage.consumers += 1;
        true
    }

    fn release(&self) -> bool {
        let mut usage = self.usage.lock().unwrap();
        usage.consumers -= 1;
        usage.retired && usage.consumers == 0
    }

    fn remove_from_owner(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.revisions_by_key.lock().unwrap().remove(&self.key);
        }
    }

    async fn retire(&self) {
        let collect = {
            let mut usage = self.usage.lock().unwrap();
            let collect = !usage.retired && usage.consumers == 0;
            usage.retired = true;
            collect
        };
        if collect {
            self.mount.dispose().await;
            self.remove_from_owner();
        }
    }
}

struct Lease {
    revision: Arc<Revision>,
    released: AtomicBool,
}

impl Lease {
    fn new(revision: Arc<Revision>) -> Option<Arc<Self>> {
        Self::with_retention(revision, false)
    }

    fn inherited(revision: Arc<Revision>) -> Option<Arc<Self>> {
        Self::with_retention(revision, true)
    }

    fn with_retention(revision: Arc<Revision>, inherited: bool) -> Option<Arc<Self>> {
        let retained = if inherited {
            revision.retain_inherited()
        } else {
            revision.retain()
        };
        if !retained {
            return None;
        }
        Some(Arc::new(Self {
            revision,
            released: AtomicBool::new(false),
        }))
    }

    fn can_collect(&self) -> bool {
        !self.released.swap(true, Ordering::AcqRel) && self.revision.release()
    }

    async fn close(&self) {
        if self.can_collect() {
            self.revision.mount.dispose().await;
            self.revision.remove_from_owner();
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if self.can_collect() {
            let revision = self.revision.clone();
            let dispose = async move {
                revision.mount.dispose().await;
                revision.remove_from_owner();
            };
            if let Ok(handle) = dsh_prelude::tokio::runtime::Handle::try_current() {
                handle.spawn(dispose);
            } else {
                // Tests and embedders may drop the final lease outside Tokio.
                // Disposal is an effect, not a best-effort hint, so complete it
                // synchronously where no runtime exists to receive a spawn.
                dsh_prelude::futures::executor::block_on(dispose);
            }
        }
    }
}

#[derive(Clone)]
enum Activation {
    Ready(Arc<Revision>),
    Broken(String),
}

struct Entry {
    definition: Definition,
    /// Its place in the order the presets were declared or registered in.
    place: u64,
    /// Replaced when a broken preset is tried again.
    activation: Mutex<watch::Receiver<Option<Activation>>>,
}

impl Entry {
    async fn activated(&self) -> Activation {
        let mut activation = self.activation.lock().unwrap().clone();
        let result = activation.wait_for(Option::is_some).await;
        match result {
            Ok(state) => state.clone().expect("ready preset"),
            Err(_) => Activation::Broken("preset activation was interrupted".into()),
        }
    }

    async fn diagnostic(&self) -> Option<String> {
        match self.activated().await {
            Activation::Ready(revision) => {
                let Some(lease) = Lease::new(revision) else {
                    return Some("preset was removed while loading".into());
                };
                let diagnostic = lease.revision.mount.diagnostic().await;
                lease.close().await;
                diagnostic
            }
            Activation::Broken(error) => Some(error),
        }
    }
}

/// A preset whose rows start later. Its document can be read.
struct Declared {
    definition: Definition,
    /// The key its revision is going to have, for a plugin that asks before.
    key: Option<u64>,
    place: u64,
}

struct ScopeBinding {
    _lease: Arc<Lease>,
}

/// The deployment may omit a default (headless session adoption). A volatile
/// user selection takes precedence until it is cleared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentPresetRegistryConfig {
    pub default: Option<String>,
    pub selected_default: Option<String>,
}

pub struct AgentPresetRegistry {
    mounter: Arc<dyn PresetMounter>,
    entries: Mutex<BTreeMap<String, Arc<Entry>>>,
    declared: Mutex<BTreeMap<String, Declared>>,
    next_place: AtomicU64,
    deployment_default: Option<String>,
    selected_default: Mutex<Option<String>>,
    next_generation: AtomicU64,
    /// semantic parent generation keyed by the bound scope's Cordis key.
    scope_parents: Mutex<HashMap<u64, u64>>,
    scope_bindings: Mutex<HashMap<u64, ScopeBinding>>,
    revisions_by_key: Mutex<HashMap<u64, Arc<Revision>>>,
    event_plane: Mutex<Option<Arc<EventPlane>>>,
    selection_locks: Mutex<HashMap<String, Arc<dsh_prelude::tokio::sync::Mutex<()>>>>,
}

impl AgentPresetRegistry {
    pub fn new(
        mounter: Arc<dyn PresetMounter>,
        deployment_default: String,
        selected: Option<String>,
    ) -> Self {
        Self::from_config(mounter, AgentPresetRegistryConfig {
            default: Some(deployment_default),
            selected_default: selected,
        })
    }

    pub fn from_config(mounter: Arc<dyn PresetMounter>, config: AgentPresetRegistryConfig) -> Self {
        Self {
            mounter,
            entries: Mutex::default(),
            declared: Mutex::default(),
            next_place: AtomicU64::new(0),
            deployment_default: config.default,
            selected_default: Mutex::new(config.selected_default),
            next_generation: AtomicU64::new(1),
            scope_parents: Mutex::new(HashMap::new()),
            scope_bindings: Mutex::new(HashMap::new()),
            revisions_by_key: Mutex::new(HashMap::new()),
            event_plane: Mutex::new(None),
            selection_locks: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_default(&self, selection: Option<String>) {
        *self.selected_default.lock().unwrap() = selection;
    }

    pub fn default_id(&self) -> Option<String> {
        self.selected_default
            .lock()
            .unwrap()
            .clone()
            .or_else(|| self.deployment_default.clone())
    }

    fn requested_id(&self, requested: Option<&str>) -> Result<String> {
        requested.map(str::to_owned).or_else(|| self.default_id()).ok_or_else(|| {
            anyhow!("agent-preset/no-default: No default agent preset is configured. Specify a preset or configure `default`.")
        })
    }

    fn get(&self, id: &str) -> Result<Arc<Entry>> {
        self.entries
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(|| anyhow!("Unknown agent preset: {id}"))
    }

    fn take_place(&self) -> u64 {
        self.next_place.fetch_add(1, Ordering::Relaxed)
    }

    /// Let the document of a preset be read before the preset is registered.
    pub fn declare(&self, definition: Definition) {
        self.declared.lock().unwrap().insert(definition.id.clone(), Declared { definition, key: None, place: self.take_place() });
    }

    /// Declare a preset whose scope can be leased before it is registered.
    /// Returns its key, or `None` when another preset has the id.
    fn reserve(&self, definition: &Definition) -> Option<u64> {
        let entries = self.entries.lock().unwrap();
        let mut declared = self.declared.lock().unwrap();
        if entries.contains_key(&definition.id) || declared.contains_key(&definition.id) {
            return None;
        }
        let key = self.mounter.reserve()?;
        declared.insert(definition.id.clone(), Declared { definition: definition.clone(), key: Some(key), place: self.take_place() });
        Some(key)
    }

    fn withdraw_reserved(&self, id: &str, key: u64) {
        let mut declared = self.declared.lock().unwrap();
        if declared.get(id).is_some_and(|preset| preset.key == Some(key)) {
            declared.remove(id);
        }
    }

    /// Forget a declared preset that is not going to be registered.
    pub fn withdraw(&self, id: &str) {
        self.declared.lock().unwrap().remove(id);
    }

    fn definition(&self, id: &str) -> Option<Definition> {
        let registered = self.entries.lock().unwrap().get(id).map(|entry| entry.definition.clone());
        registered.or_else(|| self.declared.lock().unwrap().get(id).map(|preset| preset.definition.clone()))
    }

    pub async fn register(self: &Arc<Self>, ctx: &Context, definition: Definition) -> Result<()> {
        let id = definition.id.clone();
        ensure!(!id.trim().is_empty(), "Preset id must not be empty");
        let (ready, activation) = watch::channel(None);
        let (entry, reserved) = {
            let mut entries = self.entries.lock().unwrap();
            ensure!(!entries.contains_key(&id), "Duplicate agent preset: {id}");
            let declared = self.declared.lock().unwrap().remove(&id);
            let (key, place) = declared.map_or_else(|| (None, self.take_place()), |preset| (preset.key, preset.place));
            let entry = Arc::new(Entry { definition, place, activation: Mutex::new(activation) });
            entries.insert(id.clone(), entry.clone());
            (entry, key)
        };
        let registry = self.clone();
        let effect_entry = entry.clone();
        let effect_id = id.clone();
        if let Err(error) = ctx.effect(move || async move {
            registry.remove(&effect_id, &effect_entry);
            if let Activation::Ready(revision) = effect_entry.activated().await {
                revision.retire().await;
            }
        }) {
            self.remove(&id, &entry);
            return Err(error.into());
        }
        ready.send_replace(Some(self.mount(ctx, &entry.definition, reserved).await));
        Ok(())
    }

    /// The plugin worker ended and a new one has the app's own rows. The
    /// presets run their rows in it again, and those that could not start,
    /// as when the worker ended while the app started, get another try.
    pub async fn worker_restarted(self: &Arc<Self>, ctx: &Context) {
        let mut revisions: Vec<_> = self.revisions_by_key.lock().unwrap().values().cloned().collect();
        revisions.sort_by_key(|revision| revision.key);
        for revision in revisions {
            revision.mount.worker_restarted().await;
        }
        let entries: Vec<_> = self.entries.lock().unwrap().values().cloned().collect();
        for entry in entries {
            if !matches!(entry.activated().await, Activation::Broken(_)) {
                continue;
            }
            let (ready, activation) = watch::channel(None);
            *entry.activation.lock().unwrap() = activation;
            ready.send_replace(Some(self.mount(ctx, &entry.definition, None).await));
        }
    }

    async fn mount(self: &Arc<Self>, ctx: &Context, definition: &Definition, reserved: Option<u64>) -> Activation {
        let id = definition.id.clone();
        let activation = match validate_rows(&definition.plugins, "") {
            Ok(()) => match reserved {
                Some(key) => self.mounter.mount_reserved(ctx, definition, key).await,
                None => self.mounter.mount(ctx, definition).await,
            },
            Err(error) => Err(error),
        };
        match activation {
            Ok(mount) => {
                let leaked = mount.leaked_services();
                if leaked.is_empty() {
                    let key = mount
                        .routing_key()
                        .unwrap_or_else(|| self.next_generation.fetch_add(1, Ordering::Relaxed));
                    let revision = Arc::new(Revision {
                        key,
                        preset_id: id.clone(),
                        mount,
                        usage: Mutex::default(),
                        owner: Arc::downgrade(self),
                    });
                    self.revisions_by_key
                        .lock()
                        .unwrap()
                        .insert(key, revision.clone());
                    Activation::Ready(revision)
                } else {
                    Activation::Broken(format!(
                        "Preset services require isolate realms: {}",
                        leaked.join(", ")
                    ))
                }
            }
            Err(error) => {
                dsh_prelude::tracing::warn!(preset = %id, %error, "agent preset activation failed");
                Activation::Broken(error.to_string())
            }
        }
    }

    fn remove(&self, id: &str, entry: &Arc<Entry>) {
        let mut entries = self.entries.lock().unwrap();
        if entries
            .get(id)
            .is_some_and(|current| Arc::ptr_eq(entry, current))
        {
            entries.remove(id);
        }
    }

    pub fn document(&self, id: &str) -> Result<Document> {
        let Definition { id, name, description, plugins, .. } =
            self.definition(id).ok_or_else(|| anyhow!("Unknown agent preset: {id}"))?;
        Ok(Document { content: stringify_preset_yaml(&plugins), agent_preset: id, name, description })
    }

    /// The plugin rows `id` declares, in composition order and without groups.
    /// A row whose `disabled` is an expression counts as `conditional`.
    pub fn composition_rows(&self, id: &str) -> Vec<Value> {
        fn flatten(rows: &Value, outer: &Value, found: &mut Vec<Value>) {
            for row in rows.as_array().into_iter().flatten() {
                let condition = row["disabled"].get("__jsExpr");
                let disabled = !matches!(&row["disabled"], Value::Null | Value::Bool(false))
                    && row["disabled"] != 0
                    && row["disabled"] != "";
                let enabled = if outer == false || (disabled && condition.is_none()) {
                    json!(false)
                } else if condition.is_some() {
                    json!("conditional")
                } else {
                    outer.clone()
                };
                if row["group"] == true {
                    flatten(&row["config"], &enabled, found);
                    continue;
                }
                let id = row["id"].as_str().filter(|id| !id.is_empty());
                let mut entry = json!({ "entryId": id, "moduleName": row["name"], "enabled": enabled });
                if let Some(condition) = condition {
                    entry["condition"] = condition.clone();
                }
                found.push(entry);
            }
        }
        let mut found = Vec::new();
        if let Ok(entry) = self.get(id) {
            flatten(&entry.definition.plugins, &json!(true), &mut found);
        }
        found
    }

    pub async fn roster(&self) -> Vec<RosterRow> {
        let default_id = self.default_id();
        let entries: Vec<_> = self.entries.lock().unwrap().values().cloned().collect();
        let mut rows = dsh_prelude::futures::future::join_all(entries.iter().map(|entry| async {
            let Definition {
                id,
                name,
                description,
                order,
                ..
            } = &entry.definition;
            RosterRow {
                id: id.clone(),
                name: name.clone(),
                description: description.clone(),
                order: *order,
                broken: entry.diagnostic().await,
                is_default: default_id.as_ref() == Some(id),
            }
        }))
        .await;
        rows.sort_by(|a, b| {
            a.order
                .unwrap_or(f64::INFINITY)
                .total_cmp(&b.order.unwrap_or(f64::INFINITY))
                .then_with(|| a.id.cmp(&b.id))
        });
        rows
    }

    /// Bind the requested revision to an agent context for its full lifetime.
    pub async fn bind(
        self: &Arc<Self>,
        requested: Option<&str>,
        agent: &Context,
    ) -> Result<String> {
        let id = self.requested_id(requested)?;
        let entry = self.get(&id)?;
        let revision = match entry.activated().await {
            Activation::Ready(revision) => revision,
            Activation::Broken(error) => {
                return Err(anyhow!("Agent preset {id} is unavailable: {error}"));
            }
        };
        let lease = Lease::new(revision).ok_or_else(|| anyhow!("Agent preset {id} was removed"))?;
        let held = lease.clone();
        let result = async {
            if let Some(error) = lease.revision.mount.diagnostic().await {
                return Err(anyhow!("Agent preset {id} is unavailable: {error}"));
            }
            let _ = held; // the permanent binding ledger owns this lease
            lease.revision.mount.bind(agent)?;
            self.install_scope_binding(agent, lease.clone())?;
            Ok(())
        }
        .await;
        if result.is_err() {
            lease.close().await;
        }
        result.map(|()| id)
    }

    /// Install or replace the permanent exact-revision binding of one scope.
    /// Rebinding drops the old lease immediately; scope disposal drops only
    /// the binding current at that time.
    fn install_scope_binding(self: &Arc<Self>, scope: &Context, lease: Arc<Lease>) -> Result<()> {
        let scope_key = scope.scope_key();
        let generation_key = lease.revision.key;
        let had_binding = self.scope_bindings.lock().unwrap().contains_key(&scope_key);
        if !had_binding {
            let owner = Arc::downgrade(self);
            scope.effect(move || async move {
                let Some(registry) = owner.upgrade() else {
                    return;
                };
                let binding = registry.scope_bindings.lock().unwrap().remove(&scope_key);
                registry.scope_parents.lock().unwrap().remove(&scope_key);
                if let Some(binding) = binding {
                    // Scope teardown is async: awaiting the lease here makes
                    // revision disposal part of the owning effect rather than
                    // detached best-effort work.
                    binding._lease.close().await;
                }
            })?;
        }
        let replaced = self
            .scope_bindings
            .lock()
            .unwrap()
            .insert(scope_key, ScopeBinding { _lease: lease });
        self.scope_parents
            .lock()
            .unwrap()
            .insert(scope_key, generation_key);
        // Dropping the replaced lease releases its user count. If it was the
        // final consumer of a retired generation, Lease::drop spawns bounded
        // disposal work rather than copying or blocking the rebind path.
        drop(replaced);
        Ok(())
    }

    /// Exact generation key currently inherited by a scope.
    pub fn generation_key_of(&self, scope: &Context) -> Option<u64> {
        self.scope_parents
            .lock()
            .unwrap()
            .get(&scope.scope_key())
            .copied()
    }

    /// Preset identity currently inherited by a scope, including retired
    /// revisions retained for that scope.
    pub fn composed_preset(&self, scope: &Context) -> Option<String> {
        let key = self.generation_key_of(scope)?;
        self.revisions_by_key
            .lock()
            .unwrap()
            .get(&key)
            .map(|revision| revision.preset_id.clone())
    }

    fn revision_by_key(&self, key: u64) -> Result<Arc<Revision>> {
        self.revisions_by_key
            .lock()
            .unwrap()
            .get(&key)
            .cloned()
            .ok_or_else(|| anyhow!("The inherited agent-preset revision is unavailable"))
    }

    fn join_revision(self: &Arc<Self>, child: &Context, revision: Arc<Revision>) -> Result<()> {
        let lease = Lease::inherited(revision)
            .ok_or_else(|| anyhow!("The inherited agent-preset revision is unavailable"))?;
        let held = lease.clone();
        let result = (|| {
            let _ = held;
            lease.revision.mount.bind(child)?;
            self.install_scope_binding(child, lease.clone())?;
            Ok(())
        })();
        if result.is_err() {
            drop(lease);
        }
        result
    }

    /// Inherit the exact revision of a parent scope. Returns `None` when the
    /// parent itself is uncomposed, matching the oracle's quiet fallback.
    pub fn compose_from(
        self: &Arc<Self>,
        child: &Context,
        parent: &Context,
    ) -> Result<Option<String>> {
        if child.scope_key() == parent.scope_key() {
            return Err(anyhow!("A scope cannot inherit its own agent preset"));
        }
        if self
            .scope_parents
            .lock()
            .unwrap()
            .contains_key(&child.scope_key())
        {
            return Err(anyhow!("This scope has already joined an agent preset"));
        }
        let Some(key) = self.generation_key_of(parent) else {
            return Ok(None);
        };
        let revision = self.revision_by_key(key)?;
        let preset = revision.preset_id.clone();
        self.join_revision(child, revision)?;
        Ok(Some(preset))
    }

    /// Async production form of exact-revision inheritance.
    pub async fn compose_from_async(
        self: &Arc<Self>,
        child: &Context,
        parent: &Context,
    ) -> Result<Option<String>> {
        if child.scope_key() == parent.scope_key() {
            return Err(anyhow!("A scope cannot inherit its own agent preset"));
        }
        if self
            .scope_parents
            .lock()
            .unwrap()
            .contains_key(&child.scope_key())
        {
            return Err(anyhow!("This scope has already joined an agent preset"));
        }
        let Some(key) = self.generation_key_of(parent) else {
            return Ok(None);
        };
        let revision = self.revision_by_key(key)?;
        let preset = revision.preset_id.clone();
        self.join_revision(child, revision)?;
        Ok(Some(preset))
    }

    /// Replace the exact mounted revision for an already composed scope.
    pub async fn recompose(self: &Arc<Self>, scope: &Context, requested: &str) -> Result<String> {
        let id = self.bind(Some(requested), scope).await?;
        if let Some(plane) = self.event_plane.lock().unwrap().clone() {
            let event = plane.event::<ToolsChangeNotice>("tools/change");
            if let Err(error) = event.emit(&ToolsChangeNotice) {
                dsh_prelude::tracing::warn!(%error, "tools/change listener failed during preset recomposition");
            }
        }
        Ok(id)
    }

    /// Type-erased exact service lookup in the revision inherited by `scope`.
    pub fn service_for(
        &self,
        scope: &Context,
        key: &str,
    ) -> Result<Option<Arc<dyn Any + Send + Sync>>> {
        let Some(generation) = self.generation_key_of(scope) else {
            return Ok(None);
        };
        let revision = self.revision_by_key(generation)?;
        Ok(revision.mount.service(key))
    }

    /// Temporarily retain the resolved active revision for a cold read. The
    /// returned lease releases and collects it even when its declaration was
    /// removed while the read was in flight.
    pub async fn acquire_scope(&self, requested: Option<&str>) -> Result<PresetScopeLease> {
        let id = self.requested_id(requested)?;
        if let Some(key) = self.reserved_key(&id) {
            return Ok(PresetScopeLease { id, key, lease: None });
        }
        let entry = self.get(&id)?;
        let revision = match entry.activated().await {
            Activation::Ready(revision) => revision,
            Activation::Broken(error) => {
                return Err(anyhow!("Agent preset {id} is unavailable: {error}"));
            }
        };
        let lease = Lease::new(revision).ok_or_else(|| anyhow!("Agent preset {id} was removed"))?;
        Ok(PresetScopeLease { id, key: lease.revision.key, lease: Some(lease) })
    }

    /// The key of a declared preset, which starts under it once it is
    /// registered. The first caller that asks for the key creates it: the
    /// app's own presets start after the plugins, so waiting for one here
    /// would never end.
    fn reserved_key(&self, id: &str) -> Option<u64> {
        let entries = self.entries.lock().unwrap();
        if entries.contains_key(id) {
            return None;
        }
        let mut declared = self.declared.lock().unwrap();
        let preset = declared.get_mut(id)?;
        if preset.key.is_none() {
            preset.key = self.mounter.reserve();
        }
        preset.key
    }

    /// Remote `agentPresets/list` projection payload.
    pub async fn remote_export_list(&self) -> crate::units::u103b::types::AgentPresetRoster {
        use crate::units::u103b::types::{AgentPresetRoster, AgentPresetRow};
        AgentPresetRoster {
            presets: self
                .roster()
                .await
                .into_iter()
                .map(|row| AgentPresetRow {
                    id: row.id,
                    is_default: row.is_default,
                    name: row.name,
                    description: row.description,
                    broken: row.broken,
                })
                .collect(),
        }
    }

    pub fn available_ids(&self) -> Vec<String> {
        self.entries.lock().unwrap().keys().cloned().collect()
    }

    /// Remote `agentPresets/read` payload with the exact structured failure.
    pub fn remote_read_result(
        &self,
        id: &str,
    ) -> std::result::Result<
        crate::units::u103b::types::AgentPresetDocument,
        crate::units::u103b::types::AgentPresetRemoteError,
    > {
        use crate::units::u103b::types::{AgentPresetDocument, AgentPresetRemoteError};
        if self.definition(id).is_none() {
            return Err(AgentPresetRemoteError::not_found(id, &self.available_ids()));
        }
        let document = self
            .document(id)
            .map_err(|error| AgentPresetRemoteError::invalid(id, &error.to_string()))?;
        Ok(AgentPresetDocument {
            agent_preset: document.agent_preset,
            content: document.content,
            name: document.name,
            description: document.description,
        })
    }

    /// Remote `agentPresets/read` payload.
    pub fn remote_read(&self, id: &str) -> Result<crate::units::u103b::types::AgentPresetDocument> {
        self.remote_read_result(id)
            .map_err(|error| anyhow!(error.message))
    }

    /// Resolve the effective id and report declaration health, as the remote
    /// resolution path does before session creation.
    pub async fn resolve(&self, requested: Option<&str>) -> Result<RosterRow> {
        let id = self.requested_id(requested)?;
        let (definition, broken) = match self.reserved_key(&id).and_then(|_| self.definition(&id)) {
            Some(definition) => (definition, None),
            None => {
                let entry = self.get(&id)?;
                (entry.definition.clone(), entry.diagnostic().await)
            }
        };
        Ok(RosterRow {
            id: definition.id,
            name: definition.name,
            description: definition.description,
            order: definition.order,
            broken,
            is_default: self.default_id().as_ref() == Some(&id),
        })
    }

    /// Serialized preset selection with exact generation comparison,
    /// durable append, and tool-schema invalidation on recomposition.
    pub async fn select(
        self: &Arc<Self>,
        agent: &dyn AgentPresetAgent,
        requested: &str,
    ) -> std::result::Result<String, crate::units::u103b::types::AgentPresetRemoteError> {
        let session_id = agent.session_id();
        let scope_key = agent.context().scope_key();
        self.select_external(
            &session_id,
            scope_key,
            agent.open_turn_start_seq(),
            agent.last_turn(),
            agent.recorded_agent_preset(),
            requested,
            |kind, data| async move { agent.append_event(kind, data).await },
        )
        .await
    }

    /// Create the lifetime owner for a non-Cordis agent execution scope.
    /// Dropping or closing it removes whichever exact revision is current at
    /// that time, matching the oracle's context disposal effect.
    pub fn external_scope(self: &Arc<Self>, scope_key: u64) -> ExternalPresetScope {
        ExternalPresetScope {
            registry: Arc::downgrade(self),
            scope_key,
            closed: AtomicBool::new(false),
        }
    }

    fn install_external_binding(&self, scope_key: u64, lease: Arc<Lease>) {
        let generation_key = lease.revision.key;
        let replaced = self
            .scope_bindings
            .lock()
            .unwrap()
            .insert(scope_key, ScopeBinding { _lease: lease });
        self.scope_parents
            .lock()
            .unwrap()
            .insert(scope_key, generation_key);
        drop(replaced);
    }

    /// Bind a revision to a process execution scope that is not represented by
    /// a Cordis `Context`. The caller must retain the matching
    /// [`ExternalPresetScope`] for the agent lifetime.
    pub async fn bind_external(
        self: &Arc<Self>,
        requested: Option<&str>,
        scope_key: u64,
    ) -> Result<String> {
        let id = self.requested_id(requested)?;
        let entry = self.get(&id)?;
        let revision = match entry.activated().await {
            Activation::Ready(revision) => revision,
            Activation::Broken(error) => {
                return Err(anyhow!("Agent preset {id} is unavailable: {error}"));
            }
        };
        let lease = Lease::new(revision).ok_or_else(|| anyhow!("Agent preset {id} was removed"))?;
        if let Some(error) = lease.revision.mount.diagnostic().await {
            lease.close().await;
            return Err(anyhow!("Agent preset {id} is unavailable: {error}"));
        }
        self.install_external_binding(scope_key, lease);
        Ok(id)
    }

    /// Recompose an external execution scope and publish the tool-schema
    /// invalidation notification after the binding succeeds.
    pub async fn recompose_external(
        self: &Arc<Self>,
        scope_key: u64,
        requested: &str,
    ) -> Result<String> {
        let id = self.bind_external(Some(requested), scope_key).await?;
        if let Some(plane) = self.event_plane.lock().unwrap().clone() {
            let event = plane.event::<ToolsChangeNotice>("tools/change");
            if let Err(error) = event.emit(&ToolsChangeNotice) {
                dsh_prelude::tracing::warn!(%error, "tools/change listener failed during preset recomposition");
            }
        }
        Ok(id)
    }

    /// Exact generation key of an external execution scope.
    pub fn generation_key_for_scope(&self, scope_key: u64) -> Option<u64> {
        self.scope_parents.lock().unwrap().get(&scope_key).copied()
    }

    /// Preset identity of an external execution scope.
    pub fn composed_preset_for_scope(&self, scope_key: u64) -> Option<String> {
        let key = self.generation_key_for_scope(scope_key)?;
        self.revisions_by_key
            .lock()
            .unwrap()
            .get(&key)
            .map(|revision| revision.preset_id.clone())
    }

    /// Every preset, also one that has failed or that starts later, in the
    /// order they were declared or registered in.
    pub fn registered(&self) -> Vec<RegisteredPreset> {
        let entries = self.entries.lock().unwrap();
        let declared = self.declared.lock().unwrap();
        let registered = entries
            .values()
            .map(|entry| {
                let activation = entry.activation.lock().unwrap().borrow().clone();
                let (rows, broken, key) = match activation {
                    Some(Activation::Ready(revision)) => (Some(revision.mount.rows()), None, Some(revision.key)),
                    Some(Activation::Broken(error)) => (None, Some(error), None),
                    None => (None, None, None),
                };
                (entry.place, RegisteredPreset { definition: entry.definition.clone(), rows, broken, key })
            });
        let starting = declared.values().map(|preset| {
            (preset.place, RegisteredPreset { definition: preset.definition.clone(), rows: None, broken: None, key: None })
        });
        let mut all: Vec<_> = registered.chain(starting).collect();
        all.sort_by_key(|(place, _)| *place);
        all.into_iter().map(|(_, preset)| preset).collect()
    }

    /// Set options of one running row of the preset `id`. The preset's
    /// definition stays, so the next registration starts from it again.
    pub async fn update_row(&self, id: &str, row: &str, options: &Map<String, Value>) -> Result<()> {
        match self.get(id)?.activated().await {
            Activation::Ready(revision) => revision.mount.update_row(row, options).await,
            Activation::Broken(error) => Err(anyhow!(error)),
        }
    }

    /// The revision an execution scope is composed from, or every one still held.
    pub fn inspect_compositions(&self, scope_key: Option<u64>) -> Vec<AgentPresetInspection> {
        let joined = scope_key.map(|scope| self.generation_key_for_scope(scope));
        let mut revisions: Vec<_> = self.revisions_by_key.lock().unwrap().values().cloned().collect();
        revisions.sort_by_key(|revision| revision.key);
        revisions
            .iter()
            .filter(|revision| joined.is_none_or(|key| key == Some(revision.key)))
            .map(|revision| AgentPresetInspection {
                id: revision.preset_id.clone(),
                modules: revision.mount.modules(),
                leaked_services: revision.mount.leaked_services(),
            })
            .collect()
    }

    /// Type-erased exact service lookup for an external execution scope.
    pub fn service_for_scope(
        &self,
        scope_key: u64,
        key: &str,
    ) -> Result<Option<Arc<dyn Any + Send + Sync>>> {
        let Some(generation) = self.generation_key_for_scope(scope_key) else {
            return Ok(None);
        };
        let revision = self.revision_by_key(generation)?;
        Ok(revision.mount.service(key))
    }

    /// Inherit the exact parent revision into an external child scope. The
    /// returned id is present only when the parent is composed.
    pub fn compose_from_external(
        self: &Arc<Self>,
        child_scope_key: u64,
        parent_scope_key: u64,
    ) -> Result<Option<String>> {
        if child_scope_key == parent_scope_key {
            return Err(anyhow!("A scope cannot inherit its own agent preset"));
        }
        if self
            .scope_parents
            .lock()
            .unwrap()
            .contains_key(&child_scope_key)
        {
            return Err(anyhow!("This scope has already joined an agent preset"));
        }
        let Some(key) = self.generation_key_for_scope(parent_scope_key) else {
            return Ok(None);
        };
        let revision = self.revision_by_key(key)?;
        let lease = Lease::inherited(revision.clone())
            .ok_or_else(|| anyhow!("The inherited agent-preset revision is unavailable"))?;
        let preset = revision.preset_id.clone();
        self.install_external_binding(child_scope_key, lease);
        Ok(Some(preset))
    }

    /// Rebind an external child scope that already joined a preset to the
    /// exact revision its parent retains. A native agent joins a preset when
    /// it is created, while a plugin may later join it to its parent's
    /// revision. Returns the parent's preset id, or `None` when the parent is
    /// not composed (the child keeps its binding).
    pub async fn rejoin_from_external(
        self: &Arc<Self>,
        child_scope_key: u64,
        parent_scope_key: u64,
    ) -> Result<Option<String>> {
        if child_scope_key == parent_scope_key {
            return Err(anyhow!("A scope cannot inherit its own agent preset"));
        }
        let Some(key) = self.generation_key_for_scope(parent_scope_key) else {
            return Ok(None);
        };
        let revision = self.revision_by_key(key)?;
        let preset = revision.preset_id.clone();
        if self.generation_key_for_scope(child_scope_key) == Some(key) {
            return Ok(Some(preset));
        }
        let lease = Lease::inherited(revision)
            .ok_or_else(|| anyhow!("The inherited agent-preset revision is unavailable"))?;
        self.release_external_scope(child_scope_key).await;
        self.install_external_binding(child_scope_key, lease);
        if let Some(plane) = self.event_plane.lock().unwrap().clone() {
            let event = plane.event::<ToolsChangeNotice>("tools/change");
            if let Err(error) = event.emit(&ToolsChangeNotice) {
                dsh_prelude::tracing::warn!(%error, "tools/change listener failed during preset rejoin");
            }
        }
        Ok(Some(preset))
    }

    async fn release_external_scope(&self, scope_key: u64) {
        let binding = self.scope_bindings.lock().unwrap().remove(&scope_key);
        self.scope_parents.lock().unwrap().remove(&scope_key);
        if let Some(binding) = binding {
            binding._lease.close().await;
        }
    }

    /// Legacy compatibility path for callers with a turn count and no event log.
    /// Native Agent resolvers use `select_with_facts` for exact log commitment.
    /// `append` commits the durable session event and is invoked only after
    /// recomposition succeeds.
    pub async fn select_external<Fut>(
        self: &Arc<Self>,
        session_id: &str,
        scope_key: u64,
        open_turn_start_seq: Option<u64>,
        last_turn: u64,
        recorded_agent_preset: Option<String>,
        requested: &str,
        append: impl FnOnce(&'static str, Value) -> Fut,
    ) -> std::result::Result<String, crate::units::u103b::types::AgentPresetRemoteError>
    where
        Fut: std::future::Future<Output = Result<()>>,
    {
        self.select_with_facts(
            session_id,
            scope_key,
            || {
                let locked = open_turn_start_seq.is_some()
                    || (last_turn > 0 && recorded_agent_preset.is_some());
                (locked, recorded_agent_preset)
            },
            requested,
            append,
        ).await
    }

    /// Query live commitment and the current preset inside the switch queue,
    /// after any earlier selection finished appending its record.
    pub async fn select_with_facts<Fut>(
        self: &Arc<Self>,
        session_id: &str,
        scope_key: u64,
        facts: impl FnOnce() -> (bool, Option<String>),
        requested: &str,
        append: impl FnOnce(&'static str, Value) -> Fut,
    ) -> std::result::Result<String, crate::units::u103b::types::AgentPresetRemoteError>
    where
        Fut: std::future::Future<Output = Result<()>>,
    {
        use crate::units::u103b::types::AgentPresetRemoteError;
        let lock = self
            .selection_locks
            .lock()
            .unwrap()
            .entry(session_id.to_owned())
            .or_insert_with(|| Arc::new(dsh_prelude::tokio::sync::Mutex::new(())))
            .clone();
        let _selection = lock.lock().await;
        let _lock_cleanup = SelectionLockCleanup {
            registry: Arc::downgrade(self),
            session_id: session_id.to_owned(),
            lock: lock.clone(),
        };
        let (locked, recorded_agent_preset) = facts();
        if locked {
            return Err(AgentPresetRemoteError::locked(session_id, requested));
        }
        let current_key = self.generation_key_for_scope(scope_key);
        let current = current_key.and_then(|key| {
            self.revisions_by_key
                .lock()
                .unwrap()
                .get(&key)
                .map(|revision| (revision.preset_id.clone(), revision.key))
        });
        let target_is_current = current.as_ref().is_some_and(|(id, _)| id == requested)
            && recorded_agent_preset.as_deref() == Some(requested);
        let target_key = match self.acquire_scope(Some(requested)).await {
            Ok(lease) => {
                let key = lease.generation_key();
                lease.close().await;
                key
            }
            Err(error) => {
                let available = self
                    .entries
                    .lock()
                    .unwrap()
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>();
                if self.entries.lock().unwrap().contains_key(requested) {
                    return Err(AgentPresetRemoteError::invalid(
                        requested,
                        &error.to_string(),
                    ));
                }
                return Err(AgentPresetRemoteError::not_found(requested, &available));
            }
        };
        if target_is_current && current.is_some_and(|(_, key)| key == target_key) {
            return Ok(requested.to_owned());
        }
        self.recompose_external(scope_key, requested)
            .await
            .map_err(|error| AgentPresetRemoteError::invalid(requested, &error.to_string()))?;
        append(SELECTED_EVENT, json!({"agentPreset":requested}))
            .await
            .map_err(|error| AgentPresetRemoteError::invalid(requested, &error.to_string()))?;
        Ok(requested.to_owned())
    }

    pub fn attach_event_plane(&self, plane: Arc<EventPlane>) {
        *self.event_plane.lock().unwrap() = Some(plane);
    }
}

/// RAII owner of one external execution scope's preset participation. Keep
/// this value for exactly the agent/scope lifetime. Closing or dropping it is
/// the non-Cordis equivalent of the oracle's scoped context effect.
pub struct ExternalPresetScope {
    registry: std::sync::Weak<AgentPresetRegistry>,
    scope_key: u64,
    closed: AtomicBool,
}

impl ExternalPresetScope {
    pub fn scope_key(&self) -> u64 {
        self.scope_key
    }

    pub async fn close(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(registry) = self.registry.upgrade() {
            registry.release_external_scope(self.scope_key).await;
        }
    }
}

impl Drop for ExternalPresetScope {
    fn drop(&mut self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        let Some(registry) = self.registry.upgrade() else {
            return;
        };
        let scope_key = self.scope_key;
        if let Ok(handle) = dsh_prelude::tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                registry.release_external_scope(scope_key).await;
            });
        } else {
            std::thread::spawn(move || {
                dsh_prelude::futures::executor::block_on(
                    registry.release_external_scope(scope_key),
                );
            });
        }
    }
}

struct SelectionLockCleanup {
    registry: std::sync::Weak<AgentPresetRegistry>,
    session_id: String,
    lock: Arc<dsh_prelude::tokio::sync::Mutex<()>>,
}

impl Drop for SelectionLockCleanup {
    fn drop(&mut self) {
        // While the lock is uncontended its only owners are the ledger, the
        // selection in progress, and this guard. Removing that idle entry keeps
        // the lock ledger bounded in live blank sessions; a contended entry is
        // retained because replacing it would split the serialization chain.
        if Arc::strong_count(&self.lock) != 3 {
            return;
        }
        let Some(registry) = self.registry.upgrade() else {
            return;
        };
        let mut locks = registry.selection_locks.lock().unwrap();
        if locks
            .get(&self.session_id)
            .is_some_and(|current| Arc::ptr_eq(current, &self.lock))
        {
            locks.remove(&self.session_id);
        }
    }
}

/// Session facts needed by preset selection through an external
/// execution scope. This is the production remote boundary: unlike
/// [`AgentPresetAgent`], it does not require the core Agent to own a Cordis
/// `Context` object.
#[async_trait]
pub trait AgentPresetSelectionAgent: Send + Sync {
    fn session_id(&self) -> String;
    fn scope_key(&self) -> u64;
    fn selection_facts(&self) -> (bool, Option<String>);
    async fn append_event(&self, kind: &str, data: Value) -> Result<()>;
}

/// Agent facts needed by blank-session preset selection. Production session
/// agents implement this narrow port; keeping it here avoids a dependency
/// cycle with the session-controller crate.
#[async_trait]
pub trait AgentPresetAgent: Send + Sync {
    fn session_id(&self) -> String;
    fn context(&self) -> Context;
    fn open_turn_start_seq(&self) -> Option<u64>;
    fn last_turn(&self) -> u64;
    fn recorded_agent_preset(&self) -> Option<String>;
    async fn append_event(&self, kind: &str, data: Value) -> Result<()>;
}

/// Recomposition notification payload. Rust's event plane is typed and no
/// shared tools payload type exists yet; this zero-sized domain payload keeps
/// the emission deterministic without retaining tool schema copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolsChangeNotice;

/// Retained preset-generation read lease. Holding it pins the revision's
/// loader activation; dropping it releases asynchronously if it is the final
/// consumer of a retired generation.
pub struct PresetScopeLease {
    id: String,
    key: u64,
    /// `None` for a preset that is going to be registered under `key`.
    lease: Option<Arc<Lease>>,
}

impl PresetScopeLease {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn generation_key(&self) -> u64 {
        self.key
    }

    pub async fn close(self) {
        if let Some(lease) = self.lease {
            lease.close().await;
        }
    }
}

/// Canonical typed input for `session/event` on the Rust Cordis event plane.
/// The TypeScript event carries the Session object plus envelope. Rust already
/// has identity-keyed session facades rather than a single Session object type,
/// so the cross-plugin contract carries the session id and committed envelope
/// data required by forwarders.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionEventNotice {
    pub session_id: String,
    pub event_type: String,
    pub data: Value,
}

pub struct RegistryPlugin(pub Arc<AgentPresetRegistry>);

/// Registers presets that bridged JS plugins pass to `ctx.agentPresets.register`.
struct JsPresetMirror(Arc<AgentPresetRegistry>);

#[async_trait]
impl dsh_cordis::js_bridge::JsAgentPresetMirror for JsPresetMirror {
    async fn mirror_preset(&self, ctx: &Context, definition: &Value) -> Result<()> {
        let definition: Definition = dsh_prelude::serde_json::from_value(definition.clone())
            .map_err(|error| anyhow!("invalid agent preset definition: {error}"))?;
        // A JS plugin applies in boot order, before rows of later groups
        // provide the agent-level services a preset composes; native preset
        // rows wait for a settled host, and so does this registration. The
        // plugin can lease the preset's scope meanwhile.
        match ctx.get_str::<dsh_cordis::HostSettled>(dsh_cordis::HOST_SETTLED_SERVICE_KEY) {
            Some(settled) if !settled.is_settled() => {
                let registry = self.0.clone();
                if let Some(key) = registry.reserve(&definition) {
                    let (registry, id) = (registry.clone(), definition.id.clone());
                    ctx.effect(move || async move { registry.withdraw_reserved(&id, key) })?;
                }
                let ctx = ctx.clone();
                dsh_prelude::tokio::spawn(async move {
                    settled.wait().await;
                    if let Err(error) = registry.register(&ctx, definition).await {
                        dsh_prelude::tracing::warn!(%error, "deferred agent preset registration failed");
                    }
                });
                Ok(())
            }
            _ => self.0.register(ctx, definition).await,
        }
    }
}

#[async_trait]
impl Plugin for RegistryPlugin {
    fn name(&self) -> &'static str {
        SERVICE
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide(SERVICE, self.0.clone())?;
        // `agentPresets.defaultId` is a synchronous getter; every worker
        // activation scope carries the default current when it is read.
        let registry = Arc::downgrade(&self.0);
        ctx.provide(
            "agentPresetDefaultId",
            Arc::new(dsh_cordis::js_bridge::JsServiceSource(Box::new(move || {
                registry
                    .upgrade()
                    .and_then(|registry| registry.default_id())
                    .map_or(Value::Null, Value::String)
            }))),
        )?;
        ctx.provide(
            dsh_cordis::js_bridge::JS_AGENT_PRESET_MIRROR_SERVICE_KEY,
            Arc::new(dsh_cordis::js_bridge::JsAgentPresetMirrorService(Arc::new(
                JsPresetMirror(self.0.clone()),
            ))),
        )?;

        // Durable projection registration is an activation effect. Keeping the
        // handle inside the effect preserves the oracle's unregister-without-
        // invalidating-reader semantics while removing live participation.
        if let Some(projections) = ctx
            .get::<dsh_session_session_projection::units::u038a::ProjectionRegistry>(
            "sessionProjections",
        ) {
            let mut handle = projections
                .register(Arc::new(crate::units::u103b::types::AgentPresetProjection))?;
            let mut selectable = projections
                .register(Arc::new(crate::units::u103b::types::AgentPresetSelectableProjection))?;
            ctx.effect(move || async move {
                selectable.dispose();
                handle.dispose();
            })?;
        }

        // The registry's own generated Settings page is hidden, while its
        // volatile selectedDefault field remains editable through the active
        // profile document.
        if let Some(settings) = ctx.get::<dsh_settings_settings::units::u041a::SettingsForms>(
            dsh_settings_settings::units::u041a::SETTINGS_SERVICE_KEY,
        ) {
            let disposer = settings.configure(
                dsh_settings_settings::units::u041a::SettingsPresentation::auto(false),
                dsh_settings_settings::units::u041a::PresentationOwner::new(
                    "agent-preset-registry",
                ),
            )?;
            ctx.effect(move || async move {
                disposer.dispose();
            })?;
        }

        if let Some(plane) = ctx.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
            self.0.attach_event_plane(plane.clone());
            let selected = plane.event::<Vec<Value>>("agent-preset/selected");
            let forward = plane
                .event::<dsh_core_session::units::u023a::SessionEventPublication>("session/event");
            forward.on(
                ctx,
                false,
                move |publication: &dsh_core_session::units::u023a::SessionEventPublication| {
                    if publication.event.kind != SELECTED_EVENT {
                        return Ok(());
                    }
                    let Some(agent_preset) = publication
                        .event
                        .data
                        .get("agentPreset")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                    else {
                        return Ok(());
                    };
                    selected.emit(&vec![
                        json!(publication.session.id().to_string()),
                        json!(agent_preset),
                    ])
                },
            )?;
        }
        Ok(())
    }
}

pub const SELECTED_EVENT: &str = "agent-preset/selected";

pub fn selection_event(preset: &str) -> Value {
    json!({ "type": SELECTED_EVENT, "data": { "agentPreset": preset } })
}

pub fn apply_selection(state: &mut Option<String>, event: &Value) {
    if event["type"] == SELECTED_EVENT
        && let Some(preset) = event["data"]["agentPreset"].as_str()
    {
        *state = Some(preset.to_owned());
    }
}

pub mod composition;
pub mod definition;
pub mod display;
pub mod remote;
pub mod types;

pub use composition::{
    ActiveCompositionModule, AgentPresetComposition, AgentPresetCompositionRow,
    AgentPresetInspection, CompositionRowEnablement, DefinitionComposition, FiberState,
    MountedEntry, RowAudit, active_composition_modules, definition_composition,
    inactive_definition_composition, mount_detail, mounted_composition_rows,
};
pub use definition::{PresetDefinition, entry_list_problem, validate_definition};
pub use display::{
    BuiltInPresetCopyKey, PresetDisplaySource, PresetDisplayText, is_built_in_preset,
    preset_display_text,
};
/// Compatibility alias for the single canonical state machine. The legacy
/// second implementation was removed; this alias does not introduce another
/// state owner or retention ledger.
pub type Registry = AgentPresetRegistry;

use dsh_cordis::js_bridge::stringify_preset_yaml;

/// Event payload appended when a blank session selects a preset.
pub fn selection_event_data(agent_preset: &str) -> Value {
    json!({"agentPreset": agent_preset})
}

pub use remote::{
    AgentPresetAgentLookup, AgentPresetAgentResolver, register_remote_methods,
    registered_remote_methods,
};
pub use types::{
    AgentPresetDocument, AgentPresetErrorCode, AgentPresetProjection, AgentPresetProjectionState,
    AgentPresetRemoteError, AgentPresetRoster, AgentPresetRow, PROJECTION_KEY,
    PROJECTION_STATE_VERSION, projection_apply, projection_init,
};

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_cordis::Runtime;
    use dsh_prelude::serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    struct CaptureContexts(Arc<Mutex<Vec<Context>>>);

    #[async_trait]
    impl Plugin for CaptureContexts {
        fn name(&self) -> &'static str {
            "capture-context"
        }

        async fn apply(&self, ctx: &Context) -> Result<()> {
            self.0.lock().unwrap().push(ctx.clone());
            Ok(())
        }
    }

    struct TestMounter {
        service: Arc<dyn Any + Send + Sync>,
        mounted: AtomicUsize,
        disposed: Arc<AtomicUsize>,
    }

    struct TestMount {
        service: Arc<dyn Any + Send + Sync>,
        disposed: Arc<AtomicUsize>,
    }

    #[async_trait]
    impl PresetMounter for TestMounter {
        async fn mount(
            &self,
            _ctx: &Context,
            _definition: &Definition,
        ) -> Result<Arc<dyn MountedPreset>> {
            self.mounted.fetch_add(1, AtomicOrdering::Relaxed);
            Ok(Arc::new(TestMount {
                service: self.service.clone(),
                disposed: self.disposed.clone(),
            }))
        }
    }

    #[async_trait]
    impl MountedPreset for TestMount {
        async fn diagnostic(&self) -> Option<String> {
            None
        }

        fn bind(&self, _agent: &Context) -> Result<()> {
            Ok(())
        }

        async fn dispose(&self) {
            self.disposed.fetch_add(1, AtomicOrdering::Relaxed);
        }

        fn service(&self, key: &str) -> Option<Arc<dyn Any + Send + Sync>> {
            (key == "test/service").then(|| self.service.clone())
        }
    }

    struct TestAgent {
        session_id: String,
        context: Context,
        open_turn_start_seq: Option<u64>,
        last_turn: u64,
        recorded: Mutex<Option<String>>,
        appended: Mutex<Vec<Value>>,
    }

    #[async_trait]
    impl AgentPresetAgent for TestAgent {
        fn session_id(&self) -> String {
            self.session_id.clone()
        }

        fn context(&self) -> Context {
            self.context.clone()
        }

        fn open_turn_start_seq(&self) -> Option<u64> {
            self.open_turn_start_seq
        }

        fn last_turn(&self) -> u64 {
            self.last_turn
        }

        fn recorded_agent_preset(&self) -> Option<String> {
            self.recorded.lock().unwrap().clone()
        }

        async fn append_event(&self, kind: &str, data: Value) -> Result<()> {
            self.appended
                .lock()
                .unwrap()
                .push(json!({"type":kind,"data":data}));
            *self.recorded.lock().unwrap() = data
                .get("agentPreset")
                .and_then(Value::as_str)
                .map(str::to_owned);
            Ok(())
        }
    }

    fn definition(id: &str, order: Option<f64>) -> Definition {
        Definition {
            id: id.into(),
            name: None,
            description: None,
            order,
            plugins: json!([{"name":"tool"}]),
        }
    }

    async fn runtime_contexts() -> (Runtime, Arc<Mutex<Vec<Context>>>) {
        let mut runtime = Runtime::new();
        let contexts = Arc::new(Mutex::new(Vec::new()));
        runtime
            .mount(&CaptureContexts(contexts.clone()))
            .await
            .unwrap();
        runtime
            .mount(&CaptureContexts(contexts.clone()))
            .await
            .unwrap();
        (runtime, contexts)
    }

    async fn registry() -> (
        Arc<AgentPresetRegistry>,
        Arc<Mutex<Vec<Context>>>,
        Runtime,
        Arc<AtomicUsize>,
    ) {
        let (runtime, contexts) = runtime_contexts().await;
        let host = contexts.lock().unwrap()[0].clone();
        let disposed = Arc::new(AtomicUsize::new(0));
        let registry = Arc::new(AgentPresetRegistry::new(
            Arc::new(TestMounter {
                service: Arc::new(String::from("service")),
                mounted: AtomicUsize::new(0),
                disposed: disposed.clone(),
            }),
            "standard".into(),
            None,
        ));
        registry
            .register(&host, definition("z", None))
            .await
            .unwrap();
        registry
            .register(&host, definition("standard", Some(1.0)))
            .await
            .unwrap();
        registry
            .register(&host, definition("a", Some(1.0)))
            .await
            .unwrap();
        (registry, contexts, runtime, disposed)
    }

    #[dsh_prelude::tokio::test]
    async fn a_chats_preset_label_is_read_from_its_declaration() {
        let (registry, contexts, _runtime, _disposed) = registry().await;
        let host = contexts.lock().unwrap()[0].clone();
        let mut named = definition("named", None);
        named.name = Some("Named".into());
        registry.register(&host, named).await.unwrap();
        let label = |recorded| super::remote::display_source(&registry, recorded);
        assert_eq!(label(Some("named")), json!({ "id": "named", "name": "Named" }));
        assert_eq!(label(Some("z")), json!({ "id": "z" }));
        assert_eq!(label(Some("gone")), Value::Null);
        assert_eq!(label(None), Value::Null);
    }

    #[dsh_prelude::tokio::test]
    async fn composition_rows_are_flat_and_inherit_their_groups_state() {
        let (registry, contexts, _runtime, _disposed) = registry().await;
        let host = contexts.lock().unwrap()[0].clone();
        let mut rows = definition("rows", None);
        rows.plugins = json!([
            { "id": "one", "name": "tool" },
            { "name": "off", "disabled": true },
            { "id": "group", "name": "group", "group": true, "disabled": { "__jsExpr": "!env.X" }, "config": [
                { "id": "maybe", "name": "inner" },
                { "id": "never", "name": "inner", "disabled": 1 },
            ] },
            { "id": "asks", "name": "tool", "disabled": { "__jsExpr": "env.Y" } },
        ]);
        registry.register(&host, rows).await.unwrap();
        assert_eq!(
            json!(registry.composition_rows("rows")),
            json!([
                { "entryId": "one", "moduleName": "tool", "enabled": true },
                { "entryId": null, "moduleName": "off", "enabled": false },
                { "entryId": "maybe", "moduleName": "inner", "enabled": "conditional" },
                { "entryId": "never", "moduleName": "inner", "enabled": false },
                { "entryId": "asks", "moduleName": "tool", "enabled": "conditional", "condition": "env.Y" },
            ])
        );
        assert!(registry.composition_rows("none").is_empty());
    }

    #[dsh_prelude::tokio::test]
    async fn roster_sorting_and_duplicate_rejection_match_the_oracle() {
        let (registry, _contexts, runtime, _disposed) = registry().await;
        let ids = registry
            .roster()
            .await
            .into_iter()
            .map(|row| row.id)
            .collect::<Vec<_>>();
        assert_eq!(ids, ["a", "standard", "z"]);
        let host = _contexts.lock().unwrap()[0].clone();
        let error = registry
            .register(&host, definition("a", None))
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("Duplicate agent preset: a"));
        // Plugins see them in the order they were declared or registered in.
        registry.declare(definition("later", None));
        registry.register(&host, definition("b", None)).await.unwrap();
        for _ in 0..2 {
            let ids: Vec<_> = registry.registered().into_iter().map(|preset| preset.definition.id).collect();
            assert_eq!(ids, ["z", "standard", "a", "later", "b"]);
            let _ = registry.register(&host, definition("later", None)).await;
        }
        runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn child_inherits_the_exact_parent_generation_and_services() {
        let (registry, contexts, runtime, disposed) = registry().await;
        let parent = contexts.lock().unwrap()[0].clone();
        let child = contexts.lock().unwrap()[1].clone();
        registry.bind(Some("standard"), &parent).await.unwrap();
        assert_eq!(
            registry.compose_from(&child, &parent).unwrap(),
            Some("standard".to_owned())
        );
        assert_eq!(
            registry.generation_key_of(&parent),
            registry.generation_key_of(&child)
        );
        let service = registry
            .service_for(&child, "test/service")
            .unwrap()
            .expect("inherited service");
        assert_eq!(service.downcast::<String>().unwrap().as_str(), "service");
        registry.recompose(&parent, "a").await.unwrap();
        assert_eq!(registry.composed_preset(&child), Some("standard".into()));
        assert!(
            registry
                .service_for(&child, "test/service")
                .unwrap()
                .is_some()
        );
        runtime.shutdown().await;
        assert!(disposed.load(AtomicOrdering::Relaxed) >= 1);
    }

    /// Mounts nothing while the plugin worker is gone.
    #[derive(Default)]
    struct WorkerMounter {
        gone: std::sync::atomic::AtomicBool,
        restarted: Arc<AtomicUsize>,
    }

    struct WorkerMount(Arc<AtomicUsize>);

    #[async_trait]
    impl PresetMounter for WorkerMounter {
        async fn mount(&self, _: &Context, _: &Definition) -> Result<Arc<dyn MountedPreset>> {
            dsh_prelude::anyhow::ensure!(!self.gone.load(AtomicOrdering::Relaxed), "the worker is gone");
            Ok(Arc::new(WorkerMount(self.restarted.clone())))
        }
    }

    #[async_trait]
    impl MountedPreset for WorkerMount {
        async fn diagnostic(&self) -> Option<String> {
            None
        }

        fn bind(&self, _: &Context) -> Result<()> {
            Ok(())
        }

        async fn dispose(&self) {}

        async fn worker_restarted(&self) {
            self.0.fetch_add(1, AtomicOrdering::Relaxed);
        }
    }

    #[dsh_prelude::tokio::test]
    async fn a_new_worker_brings_back_every_preset() {
        let (runtime, contexts) = runtime_contexts().await;
        let (host, open, new) = {
            let contexts = contexts.lock().unwrap();
            (contexts[0].clone(), contexts[1].clone(), contexts[0].clone())
        };
        let mounter = Arc::new(WorkerMounter::default());
        let registry = Arc::new(AgentPresetRegistry::new(mounter.clone(), "standard".into(), None));
        registry.register(&host, definition("standard", None)).await.unwrap();
        registry.bind(None, &open).await.unwrap();
        let revision = registry.generation_key_of(&open);
        mounter.gone.store(true, AtomicOrdering::Relaxed);
        registry.register(&host, definition("late", None)).await.unwrap();
        assert!(registry.bind(Some("late"), &new).await.is_err());

        mounter.gone.store(false, AtomicOrdering::Relaxed);
        registry.worker_restarted(&host).await;
        assert_eq!(mounter.restarted.load(AtomicOrdering::Relaxed), 1, "the one that ran");
        assert_eq!(registry.generation_key_of(&open), revision, "the open chat keeps its revision");
        assert_eq!(registry.bind(Some("late"), &new).await.unwrap(), "late");
        runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn blank_session_selection_recomposes_appends_and_fences_started_sessions() {
        let (registry, contexts, runtime, _disposed) = registry().await;
        let child = contexts.lock().unwrap()[1].clone();
        registry.bind(Some("standard"), &child).await.unwrap();
        let agent = TestAgent {
            session_id: "session-1".into(),
            context: child.clone(),
            open_turn_start_seq: None,
            last_turn: 0,
            recorded: Mutex::new(Some("standard".into())),
            appended: Mutex::new(Vec::new()),
        };
        assert_eq!(
            registry.select(&agent, "standard").await.unwrap(),
            "standard"
        );
        assert!(agent.appended.lock().unwrap().is_empty());
        assert_eq!(registry.select(&agent, "a").await.unwrap(), "a");
        assert_eq!(agent.appended.lock().unwrap().len(), 1);
        assert_eq!(registry.composed_preset(&child), Some("a".into()));
        let locked = TestAgent {
            session_id: "session-2".into(),
            context: child,
            open_turn_start_seq: Some(1),
            last_turn: 1,
            recorded: Mutex::new(None),
            appended: Mutex::new(Vec::new()),
        };
        let error = registry.select(&locked, "standard").await.unwrap_err();
        assert_eq!(error.code.as_str(), "agent-preset/locked");
        runtime.shutdown().await;
    }
}
