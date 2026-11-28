//! Declarative agent preset definitions and retained activation revisions.

use dsh_cordis::{Context, EVENT_PLANE_SERVICE_KEY, EventPlane, Plugin};
use dsh_prelude::{
    anyhow::{Result, anyhow, ensure},
    async_trait,
    serde::{Deserialize, Serialize},
    serde_json::{Value, json},
    tokio::sync::watch,
};
use std::{
    any::Any,
    collections::{BTreeMap, HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

pub const SERVICE: &str = "agentPresets";

/// Scope identity in the registry's binding ledger. Cordis activation scopes
/// and core Agent execution scopes are independently allocated, so mixing their
/// raw integers would alias unrelated agents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum PresetScopeKey {
    Cordis(u64),
    External(u64),
}

#[derive(Debug, Clone, Deserialize)]
pub struct Definition {
    pub id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub order: Option<f64>,
    pub plugins: Value,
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
}

#[async_trait]
pub trait MountedPreset: Send + Sync {
    async fn diagnostic(&self) -> Option<String>;
    async fn bind(&self, agent: &Context) -> Result<()>;

    /// Bind a non-Cordis agent execution scope. Implementations that cannot
    /// bind that representation must fail loudly rather than letting selection
    /// record a composition the agent does not run.
    async fn bind_scope(&self, _scope_key: u64) -> Result<()> {
        Err(anyhow!(
            "this preset revision cannot bind a non-Cordis agent execution scope"
        ))
    }

    async fn dispose(&self);

    /// Type-erased service lookup inside this revision's isolated realm.
    fn service(&self, _key: &str) -> Option<Arc<dyn Any + Send + Sync>> {
        None
    }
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
    owner: std::sync::Weak<Registry>,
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
    /// valid inheritance source while a live binding still uses it; only a
    /// fully collectable revision is unavailable.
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
        usage.consumers = usage.consumers.saturating_sub(1);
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
    activation: watch::Receiver<Option<Activation>>,
}

impl Entry {
    async fn activated(&self) -> Activation {
        let mut activation = self.activation.clone();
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

pub struct Registry {
    mounter: Arc<dyn PresetMounter>,
    entries: Mutex<BTreeMap<String, Arc<Entry>>>,
    deployment_default: String,
    selected_default: Mutex<Option<String>>,
    next_generation: AtomicU64,
    scope_parents: Mutex<HashMap<PresetScopeKey, u64>>,
    scope_bindings: Mutex<HashMap<PresetScopeKey, Arc<Lease>>>,
    binding_teardowns: Mutex<HashSet<PresetScopeKey>>,
    revisions_by_key: Mutex<HashMap<u64, Arc<Revision>>>,
    event_plane: Mutex<Option<Arc<EventPlane>>>,
    selection_locks: Mutex<HashMap<String, Arc<dsh_prelude::tokio::sync::Mutex<()>>>>,
}

impl Registry {
    pub fn new(
        mounter: Arc<dyn PresetMounter>,
        deployment_default: String,
        selected: Option<String>,
    ) -> Self {
        Self {
            mounter,
            entries: Mutex::default(),
            deployment_default,
            selected_default: Mutex::new(selected),
            next_generation: AtomicU64::new(1),
            scope_parents: Mutex::new(HashMap::new()),
            scope_bindings: Mutex::new(HashMap::new()),
            binding_teardowns: Mutex::new(HashSet::new()),
            revisions_by_key: Mutex::new(HashMap::new()),
            event_plane: Mutex::new(None),
            selection_locks: Mutex::new(HashMap::new()),
        }
    }

    pub fn set_default(&self, selection: Option<String>) {
        *self.selected_default.lock().unwrap() = selection;
    }

    pub fn default_id(&self) -> String {
        self.selected_default
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| self.deployment_default.clone())
    }

    fn get(&self, id: &str) -> Result<Arc<Entry>> {
        self.entries
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .ok_or_else(|| anyhow!("Unknown agent preset: {id}"))
    }

    pub async fn register(self: &Arc<Self>, ctx: &Context, definition: Definition) -> Result<()> {
        let id = definition.id.clone();
        ensure!(!id.trim().is_empty(), "Preset id must not be empty");
        let (ready, activation) = watch::channel(None);
        let entry = Arc::new(Entry {
            definition,
            activation,
        });
        {
            let mut entries = self.entries.lock().unwrap();
            ensure!(!entries.contains_key(&id), "Duplicate agent preset: {id}");
            entries.insert(id.clone(), entry.clone());
        }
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
        let activation = match validate_rows(&entry.definition.plugins, "") {
            Ok(()) => self.mounter.mount(ctx, &entry.definition).await,
            Err(error) => Err(error),
        };
        ready.send_replace(Some(match activation {
            Ok(mount) => {
                let key = self.next_generation.fetch_add(1, Ordering::Relaxed);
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
            }
            Err(error) => {
                dsh_prelude::tracing::warn!(preset = %id, %error, "agent preset activation failed");
                Activation::Broken(error.to_string())
            }
        }));
        Ok(())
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
        let entry = self.get(id)?;
        let Definition {
            id,
            name,
            description,
            plugins,
            ..
        } = &entry.definition;
        Ok(Document {
            agent_preset: id.clone(),
            name: name.clone(),
            description: description.clone(),
            content: stringify_entry_yaml(plugins),
        })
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
                is_default: id == &default_id,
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

    fn revision_by_key(&self, key: u64) -> Result<Arc<Revision>> {
        self.revisions_by_key
            .lock()
            .unwrap()
            .get(&key)
            .cloned()
            .ok_or_else(|| anyhow!("The inherited agent-preset revision is unavailable"))
    }

    fn ensure_cordis_binding_teardown(self: &Arc<Self>, agent: &Context) -> Result<()> {
        let scope = PresetScopeKey::Cordis(agent.scope_key());
        {
            let mut teardowns = self.binding_teardowns.lock().unwrap();
            if teardowns.contains(&scope) {
                return Ok(());
            }
            teardowns.insert(scope);
        }
        let owner = Arc::downgrade(self);
        if let Err(error) = agent.effect(move || async move {
            let Some(registry) = owner.upgrade() else {
                return;
            };
            registry.binding_teardowns.lock().unwrap().remove(&scope);
            let binding = registry.scope_bindings.lock().unwrap().remove(&scope);
            registry.scope_parents.lock().unwrap().remove(&scope);
            if let Some(binding) = binding {
                binding.close().await;
            }
        }) {
            self.binding_teardowns.lock().unwrap().remove(&scope);
            return Err(error.into());
        }
        Ok(())
    }

    /// Install or replace the permanent exact-revision binding of one scope
    /// after the revision bind has succeeded. Scope teardown closes only the
    /// binding current at that time; rebinds close the replaced lease.
    async fn install_cordis_binding(&self, agent: &Context, lease: Arc<Lease>) {
        let scope = PresetScopeKey::Cordis(agent.scope_key());
        let generation = lease.revision.key;
        let replaced = self.scope_bindings.lock().unwrap().insert(scope, lease);
        self.scope_parents.lock().unwrap().insert(scope, generation);
        if let Some(replaced) = replaced {
            replaced.close().await;
        }
    }

    async fn bind_lease_to_context(
        self: &Arc<Self>,
        id: &str,
        lease: Arc<Lease>,
        agent: &Context,
    ) -> Result<()> {
        if let Some(error) = lease.revision.mount.diagnostic().await {
            return Err(anyhow!("Agent preset {id} is unavailable: {error}"));
        }
        let generation = lease.revision.key;
        let scope = PresetScopeKey::Cordis(agent.scope_key());
        if self
            .scope_bindings
            .lock()
            .unwrap()
            .get(&scope)
            .is_some_and(|current| current.revision.key == generation)
        {
            lease.close().await;
            return Ok(());
        }
        self.ensure_cordis_binding_teardown(agent)?;
        if let Err(error) = lease.revision.mount.bind(agent).await {
            lease.close().await;
            return Err(error);
        }
        self.install_cordis_binding(agent, lease).await;
        Ok(())
    }

    /// Bind the requested revision to an agent context for its full lifetime.
    pub async fn bind(
        self: &Arc<Self>,
        requested: Option<&str>,
        agent: &Context,
    ) -> Result<String> {
        let id = requested
            .map(str::to_owned)
            .unwrap_or_else(|| self.default_id());
        let entry = self.get(&id)?;
        let revision = match entry.activated().await {
            Activation::Ready(revision) => revision,
            Activation::Broken(error) => {
                return Err(anyhow!("Agent preset {id} is unavailable: {error}"));
            }
        };
        let lease = Lease::new(revision).ok_or_else(|| anyhow!("Agent preset {id} was removed"))?;
        self.bind_lease_to_context(&id, lease, agent).await?;
        Ok(id)
    }

    /// Inherit the exact revision retained by a parent Cordis scope. Returns
    /// `None` when the parent is uncomposed, matching the oracle.
    pub async fn compose_from(
        self: &Arc<Self>,
        child: &Context,
        parent: &Context,
    ) -> Result<Option<String>> {
        if child.scope_key() == parent.scope_key() {
            return Err(anyhow!("A scope cannot inherit its own agent preset"));
        }
        let child_scope = PresetScopeKey::Cordis(child.scope_key());
        if self
            .scope_bindings
            .lock()
            .unwrap()
            .contains_key(&child_scope)
        {
            return Err(anyhow!("This scope has already joined an agent preset"));
        }
        let parent_scope = PresetScopeKey::Cordis(parent.scope_key());
        let Some(key) = self
            .scope_parents
            .lock()
            .unwrap()
            .get(&parent_scope)
            .copied()
        else {
            return Ok(None);
        };
        let revision = self.revision_by_key(key)?;
        let preset = revision.preset_id.clone();
        let lease = Lease::inherited(revision)
            .ok_or_else(|| anyhow!("The inherited agent-preset revision is unavailable"))?;
        self.bind_lease_to_context(&preset, lease, child).await?;
        Ok(Some(preset))
    }

    /// Exact generation key currently inherited by a Cordis scope.
    pub fn generation_key_of(&self, scope: &Context) -> Option<u64> {
        self.scope_parents
            .lock()
            .unwrap()
            .get(&PresetScopeKey::Cordis(scope.scope_key()))
            .copied()
    }

    /// Preset identity currently inherited by a Cordis scope, including a
    /// retired revision that scope still retains.
    pub fn composed_preset(&self, scope: &Context) -> Option<String> {
        let key = self.generation_key_of(scope)?;
        self.revisions_by_key
            .lock()
            .unwrap()
            .get(&key)
            .map(|revision| revision.preset_id.clone())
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

    /// Replace the exact mounted revision for an already composed scope and
    /// publish tool-schema invalidation only after the binding succeeds.
    pub async fn recompose(self: &Arc<Self>, scope: &Context, requested: &str) -> Result<String> {
        let id = self.bind(Some(requested), scope).await?;
        self.emit_tools_change();
        Ok(id)
    }

    fn emit_tools_change(&self) {
        if let Some(plane) = self.event_plane.lock().unwrap().clone() {
            let event = plane.event::<ToolsChangeNotice>("tools/change");
            if let Err(error) = event.emit(&ToolsChangeNotice) {
                dsh_prelude::tracing::warn!(%error, "tools/change listener failed during preset recomposition");
            }
        }
    }

    /// Create the lifetime owner for a non-Cordis agent execution scope.
    pub fn external_scope(self: &Arc<Self>, scope_key: u64) -> ExternalPresetScope {
        ExternalPresetScope {
            registry: Arc::downgrade(self),
            scope_key,
            closed: AtomicBool::new(false),
        }
    }

    async fn install_external_binding(&self, scope_key: u64, lease: Arc<Lease>) {
        let scope = PresetScopeKey::External(scope_key);
        let generation = lease.revision.key;
        let replaced = self.scope_bindings.lock().unwrap().insert(scope, lease);
        self.scope_parents.lock().unwrap().insert(scope, generation);
        if let Some(replaced) = replaced {
            replaced.close().await;
        }
    }

    /// Bind a revision to a process execution scope. The caller must retain
    /// the matching [`ExternalPresetScope`] for the agent lifetime.
    pub async fn bind_external(
        self: &Arc<Self>,
        requested: Option<&str>,
        scope_key: u64,
    ) -> Result<String> {
        let id = requested
            .map(str::to_owned)
            .unwrap_or_else(|| self.default_id());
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
        let generation = lease.revision.key;
        let scope = PresetScopeKey::External(scope_key);
        if self
            .scope_bindings
            .lock()
            .unwrap()
            .get(&scope)
            .is_some_and(|current| current.revision.key == generation)
        {
            lease.close().await;
            return Ok(id);
        }
        if let Err(error) = lease.revision.mount.bind_scope(scope_key).await {
            lease.close().await;
            return Err(error);
        }
        self.install_external_binding(scope_key, lease).await;
        Ok(id)
    }

    /// Inherit the exact revision of a parent external execution scope.
    pub async fn compose_from_external(
        self: &Arc<Self>,
        child_scope_key: u64,
        parent_scope_key: u64,
    ) -> Result<Option<String>> {
        if child_scope_key == parent_scope_key {
            return Err(anyhow!("A scope cannot inherit its own agent preset"));
        }
        let child = PresetScopeKey::External(child_scope_key);
        if self.scope_bindings.lock().unwrap().contains_key(&child) {
            return Err(anyhow!("This scope has already joined an agent preset"));
        }
        let parent = PresetScopeKey::External(parent_scope_key);
        let Some(key) = self.scope_parents.lock().unwrap().get(&parent).copied() else {
            return Ok(None);
        };
        let revision = self.revision_by_key(key)?;
        let preset = revision.preset_id.clone();
        let lease = Lease::inherited(revision)
            .ok_or_else(|| anyhow!("The inherited agent-preset revision is unavailable"))?;
        if let Err(error) = lease.revision.mount.bind_scope(child_scope_key).await {
            lease.close().await;
            return Err(error);
        }
        self.install_external_binding(child_scope_key, lease).await;
        Ok(Some(preset))
    }

    /// Recompose an external execution scope and emit `tools/change` after the
    /// binding succeeds.
    pub async fn recompose_external(
        self: &Arc<Self>,
        scope_key: u64,
        requested: &str,
    ) -> Result<String> {
        let id = self.bind_external(Some(requested), scope_key).await?;
        self.emit_tools_change();
        Ok(id)
    }

    /// Exact generation key of an external execution scope.
    pub fn generation_key_for_scope(&self, scope_key: u64) -> Option<u64> {
        self.scope_parents
            .lock()
            .unwrap()
            .get(&PresetScopeKey::External(scope_key))
            .copied()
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

    /// Temporarily retain the resolved active revision for a cold scoped read.
    pub async fn acquire_scope(&self, requested: Option<&str>) -> Result<PresetScopeLease> {
        let id = requested
            .map(str::to_owned)
            .unwrap_or_else(|| self.default_id());
        let entry = self.get(&id)?;
        let revision = match entry.activated().await {
            Activation::Ready(revision) => revision,
            Activation::Broken(error) => {
                return Err(anyhow!("Agent preset {id} is unavailable: {error}"));
            }
        };
        let lease = Lease::new(revision).ok_or_else(|| anyhow!("Agent preset {id} was removed"))?;
        Ok(PresetScopeLease { id, lease })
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

    /// Remote `agentPresets/read` payload with the oracle's structured failure.
    pub fn remote_read_result(
        &self,
        id: &str,
    ) -> std::result::Result<
        crate::units::u103b::types::AgentPresetDocument,
        crate::units::u103b::types::AgentPresetRemoteError,
    > {
        use crate::units::u103b::types::{AgentPresetDocument, AgentPresetRemoteError};
        if !self.entries.lock().unwrap().contains_key(id) {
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

    async fn release_external_scope(&self, scope_key: u64) {
        let scope = PresetScopeKey::External(scope_key);
        let binding = self.scope_bindings.lock().unwrap().remove(&scope);
        self.scope_parents.lock().unwrap().remove(&scope);
        if let Some(binding) = binding {
            binding.close().await;
        }
    }

    /// Serialized blank-session selection for an external execution scope.
    /// The recorded projection reader runs inside the per-session serialization
    /// lock, and `append` commits the durable session event only after
    /// recomposition succeeds.
    pub async fn select_external<Fut, Recorded>(
        self: &Arc<Self>,
        session_id: &str,
        scope_key: u64,
        open_turn_start_seq: Option<u64>,
        last_turn: u64,
        recorded_agent_preset: Recorded,
        requested: &str,
        append: impl FnOnce(&'static str, Value) -> Fut,
    ) -> std::result::Result<String, crate::units::u103b::types::AgentPresetRemoteError>
    where
        Fut: std::future::Future<Output = Result<()>>,
        Recorded: FnOnce() -> Option<String>,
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
        if open_turn_start_seq.is_some() || last_turn > 0 {
            return Err(AgentPresetRemoteError::locked(session_id, requested));
        }
        let recorded_agent_preset = recorded_agent_preset();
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
        if !self.entries.lock().unwrap().contains_key(requested) {
            return Err(AgentPresetRemoteError::not_found(
                requested,
                &self.available_ids(),
            ));
        }
        let target_key = match self.acquire_scope(Some(requested)).await {
            Ok(lease) => {
                let key = lease.generation_key();
                lease.close().await;
                key
            }
            Err(error) => {
                return Err(AgentPresetRemoteError::invalid(
                    requested,
                    &error.to_string(),
                ));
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

/// RAII owner of one external execution scope's preset participation. Keep it
/// for exactly the agent lifetime; closing or dropping it releases whichever
/// exact revision is current at that time.
pub struct ExternalPresetScope {
    registry: std::sync::Weak<Registry>,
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
    registry: std::sync::Weak<Registry>,
    session_id: String,
    lock: Arc<dsh_prelude::tokio::sync::Mutex<()>>,
}

impl Drop for SelectionLockCleanup {
    fn drop(&mut self) {
        // Ledger entry, active selection, and this guard are the three owners
        // of an uncontended lock. Removing only in that state keeps the ledger
        // bounded without splitting concurrent selection serialization.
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

/// Session facts needed by blank-session selection through an external
/// execution scope. Production session agents implement this narrow port;
/// keeping it here avoids a dependency cycle with the session controller.
#[async_trait]
pub trait AgentPresetSelectionAgent: Send + Sync {
    fn session_id(&self) -> String;
    fn scope_key(&self) -> u64;
    fn open_turn_start_seq(&self) -> Option<u64>;
    fn last_turn(&self) -> u64;
    fn recorded_agent_preset(&self) -> Option<String>;
    async fn append_event(&self, kind: &str, data: Value) -> Result<()>;
}

/// Recomposition notification payload for `tools/change`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolsChangeNotice;

/// Retained preset-generation read lease. Holding it pins the revision's
/// loader activation; dropping it releases asynchronously when final.
pub struct PresetScopeLease {
    id: String,
    lease: Arc<Lease>,
}

impl PresetScopeLease {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn generation_key(&self) -> u64 {
        self.lease.revision.key
    }

    pub async fn close(self) {
        self.lease.close().await;
    }
}

pub struct RegistryPlugin(pub Arc<Registry>);

#[async_trait]
impl Plugin for RegistryPlugin {
    fn name(&self) -> &'static str {
        SERVICE
    }

    async fn apply(&self, ctx: &Context) -> Result<()> {
        ctx.provide(SERVICE, self.0.clone())?;
        if let Some(plane) = ctx.get::<EventPlane>(EVENT_PLANE_SERVICE_KEY) {
            self.0.attach_event_plane(plane);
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
pub mod registry;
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
pub use registry::{
    AgentPreset, AgentPresetRegistry, AgentPresetRegistryConfig, MountedRevision, PresetGeneration,
    PresetMountDriver, RegistrationHandle, duplicate_definition_ids, selection_event_data,
    stringify_entry_yaml,
};
pub use remote::{
    AgentPresetAgentLookup, AgentPresetAgentResolver, register_remote_methods,
    registered_remote_methods,
};
pub use types::{
    AgentPresetDocument, AgentPresetErrorCode, AgentPresetProjectionState, AgentPresetRemoteError,
    AgentPresetRoster, AgentPresetRow, PROJECTION_KEY, PROJECTION_STATE_VERSION, projection_apply,
    projection_init,
};

#[cfg(test)]
mod integration_tests {
    use super::*;
    use dsh_api_gateway::units::u001::gateway::TypertGatewayDispatcher;
    use dsh_api_gateway::units::u001::types::{InvokeRemoteRequest, PeerScope, ScopeDescriptor};
    use dsh_cordis::Runtime;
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
        disposed: Arc<AtomicUsize>,
    }

    struct TestMount {
        service: Arc<dyn Any + Send + Sync>,
        disposed: Arc<AtomicUsize>,
        bound_scopes: Mutex<Vec<u64>>,
    }

    #[async_trait]
    impl PresetMounter for TestMounter {
        async fn mount(
            &self,
            _ctx: &Context,
            _definition: &Definition,
        ) -> Result<Arc<dyn MountedPreset>> {
            Ok(Arc::new(TestMount {
                service: self.service.clone(),
                disposed: self.disposed.clone(),
                bound_scopes: Mutex::new(Vec::new()),
            }))
        }
    }

    #[async_trait]
    impl MountedPreset for TestMount {
        async fn diagnostic(&self) -> Option<String> {
            None
        }

        async fn bind(&self, _agent: &Context) -> Result<()> {
            Ok(())
        }

        async fn bind_scope(&self, scope_key: u64) -> Result<()> {
            self.bound_scopes.lock().unwrap().push(scope_key);
            Ok(())
        }

        async fn dispose(&self) {
            self.disposed.fetch_add(1, AtomicOrdering::Relaxed);
        }

        fn service(&self, key: &str) -> Option<Arc<dyn Any + Send + Sync>> {
            (key == "test/service").then(|| self.service.clone())
        }
    }

    struct SelectiveMounter {
        rejected_id: &'static str,
        service: Arc<dyn Any + Send + Sync>,
        disposed: Arc<AtomicUsize>,
    }

    struct RejectingMount;

    #[async_trait]
    impl PresetMounter for SelectiveMounter {
        async fn mount(
            &self,
            _ctx: &Context,
            definition: &Definition,
        ) -> Result<Arc<dyn MountedPreset>> {
            if definition.id == self.rejected_id {
                return Ok(Arc::new(RejectingMount));
            }
            Ok(Arc::new(TestMount {
                service: self.service.clone(),
                disposed: self.disposed.clone(),
                bound_scopes: Mutex::new(Vec::new()),
            }))
        }
    }

    #[async_trait]
    impl MountedPreset for RejectingMount {
        async fn diagnostic(&self) -> Option<String> {
            None
        }

        async fn bind(&self, _agent: &Context) -> Result<()> {
            Err(anyhow!("bind rejected"))
        }

        async fn bind_scope(&self, _scope_key: u64) -> Result<()> {
            Err(anyhow!("scope bind rejected"))
        }

        async fn dispose(&self) {}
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

    async fn registry_with_contexts() -> (
        Arc<Registry>,
        Arc<Mutex<Vec<Context>>>,
        Runtime,
        Arc<AtomicUsize>,
    ) {
        let (runtime, contexts) = runtime_contexts().await;
        let host = contexts.lock().unwrap()[0].clone();
        let disposed = Arc::new(AtomicUsize::new(0));
        let registry = Arc::new(Registry::new(
            Arc::new(TestMounter {
                service: Arc::new(String::from("service")),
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
    async fn child_inherits_the_exact_parent_generation_and_services() {
        let (registry, contexts, runtime, _disposed) = registry_with_contexts().await;
        let parent = contexts.lock().unwrap()[0].clone();
        let child = contexts.lock().unwrap()[1].clone();
        registry.bind(Some("standard"), &parent).await.unwrap();
        assert_eq!(
            registry.compose_from(&child, &parent).await.unwrap(),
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
        assert_eq!(registry.composed_preset(&parent), Some("a".into()));
        assert_eq!(registry.composed_preset(&child), Some("standard".into()));
        assert_ne!(
            registry.generation_key_of(&parent),
            registry.generation_key_of(&child)
        );
        assert!(
            registry
                .service_for(&child, "test/service")
                .unwrap()
                .is_some()
        );
        runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn inheritance_from_an_uncomposed_parent_is_quiet_and_rebinding_is_rejected() {
        let (registry, contexts, runtime, _disposed) = registry_with_contexts().await;
        let parent = contexts.lock().unwrap()[0].clone();
        let child = contexts.lock().unwrap()[1].clone();
        assert_eq!(registry.compose_from(&child, &parent).await.unwrap(), None);
        registry.bind(Some("standard"), &parent).await.unwrap();
        registry.bind(Some("standard"), &child).await.unwrap();
        assert!(
            registry
                .compose_from(&child, &parent)
                .await
                .unwrap_err()
                .to_string()
                .contains("already joined")
        );
        runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn external_child_inherits_the_exact_parent_generation() {
        let (registry, _contexts, runtime, _disposed) = registry_with_contexts().await;
        let parent_key = 8_001_u64;
        let child_key = 8_002_u64;
        let parent_scope = registry.external_scope(parent_key);
        let child_scope = registry.external_scope(child_key);
        registry
            .bind_external(Some("standard"), parent_key)
            .await
            .unwrap();
        assert_eq!(
            registry
                .compose_from_external(child_key, parent_key)
                .await
                .unwrap(),
            Some("standard".to_owned())
        );
        assert_eq!(
            registry.generation_key_for_scope(parent_key),
            registry.generation_key_for_scope(child_key)
        );
        registry.recompose_external(parent_key, "a").await.unwrap();
        assert_eq!(
            registry.composed_preset_for_scope(child_key),
            Some("standard".into())
        );
        assert!(
            registry
                .service_for_scope(child_key, "test/service")
                .unwrap()
                .is_some()
        );
        child_scope.close().await;
        parent_scope.close().await;
        runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn blank_selection_recomposes_appends_once_and_fences_started_sessions() {
        let (registry, _contexts, runtime, _disposed) = registry_with_contexts().await;
        let scope_key = 9_001_u64;
        let external = registry.external_scope(scope_key);
        registry
            .bind_external(Some("standard"), scope_key)
            .await
            .unwrap();
        let appended = Arc::new(Mutex::new(Vec::new()));
        let append = |kind: &'static str, data: Value| {
            let appended = appended.clone();
            async move {
                appended
                    .lock()
                    .unwrap()
                    .push(json!({"type":kind,"data":data}));
                Ok(())
            }
        };
        assert_eq!(
            registry
                .select_external(
                    "session-1",
                    scope_key,
                    None,
                    0,
                    || Some("standard".into()),
                    "standard",
                    append,
                )
                .await
                .unwrap(),
            "standard"
        );
        assert!(appended.lock().unwrap().is_empty());

        let appended = Arc::new(Mutex::new(Vec::new()));
        let append = |kind: &'static str, data: Value| {
            let appended = appended.clone();
            async move {
                appended
                    .lock()
                    .unwrap()
                    .push(json!({"type":kind,"data":data}));
                Ok(())
            }
        };
        assert_eq!(
            registry
                .select_external(
                    "session-1",
                    scope_key,
                    None,
                    0,
                    || Some("standard".into()),
                    "a",
                    append,
                )
                .await
                .unwrap(),
            "a"
        );
        assert_eq!(appended.lock().unwrap().len(), 1);
        assert_eq!(
            registry.composed_preset_for_scope(scope_key),
            Some("a".into())
        );

        let error = registry
            .select_external(
                "session-1",
                scope_key,
                Some(1),
                1,
                || Some("a".into()),
                "standard",
                |_kind, _data| async { Ok(()) },
            )
            .await
            .unwrap_err();
        assert_eq!(error.code.as_str(), "agent-preset/locked");
        assert_eq!(error.details["sessionId"], "session-1");
        assert!(registry.selection_locks.lock().unwrap().is_empty());
        external.close().await;
        assert_eq!(registry.generation_key_for_scope(scope_key), None);
        runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn failed_external_recompose_preserves_the_previous_committed_binding() {
        let (runtime, contexts) = runtime_contexts().await;
        let host = contexts.lock().unwrap()[0].clone();
        let disposed = Arc::new(AtomicUsize::new(0));
        let registry = Arc::new(Registry::new(
            Arc::new(SelectiveMounter {
                rejected_id: "bad",
                service: Arc::new(String::from("service")),
                disposed,
            }),
            "standard".into(),
            None,
        ));
        registry
            .register(&host, definition("standard", Some(1.0)))
            .await
            .unwrap();
        registry
            .register(&host, definition("bad", Some(2.0)))
            .await
            .unwrap();
        let scope_key = 9_004_u64;
        let external = registry.external_scope(scope_key);
        registry
            .bind_external(Some("standard"), scope_key)
            .await
            .unwrap();
        let generation = registry.generation_key_for_scope(scope_key);
        assert!(
            registry
                .bind_external(Some("bad"), scope_key)
                .await
                .unwrap_err()
                .to_string()
                .contains("scope bind rejected")
        );
        assert_eq!(
            registry.composed_preset_for_scope(scope_key),
            Some("standard".into())
        );
        assert_eq!(registry.generation_key_for_scope(scope_key), generation);
        assert!(
            registry
                .service_for_scope(scope_key, "test/service")
                .unwrap()
                .is_some()
        );
        external.close().await;
        runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn retired_exact_generation_survives_for_inheritance_until_final_scope_close() {
        let (host_runtime, host_contexts) = runtime_contexts().await;
        let host = host_contexts.lock().unwrap()[0].clone();
        let disposed = Arc::new(AtomicUsize::new(0));
        let registry = Arc::new(Registry::new(
            Arc::new(TestMounter {
                service: Arc::new(String::from("service")),
                disposed: disposed.clone(),
            }),
            "standard".into(),
            None,
        ));
        registry
            .register(&host, definition("standard", Some(1.0)))
            .await
            .unwrap();

        let (agent_runtime, agent_contexts) = runtime_contexts().await;
        let parent = agent_contexts.lock().unwrap()[0].clone();
        let child = agent_contexts.lock().unwrap()[1].clone();
        registry.bind(Some("standard"), &parent).await.unwrap();
        let generation = registry.generation_key_of(&parent).unwrap();
        host_runtime.shutdown().await;
        assert!(registry.roster().await.is_empty());
        assert_eq!(disposed.load(AtomicOrdering::Relaxed), 0);
        assert_eq!(
            registry.compose_from(&child, &parent).await.unwrap(),
            Some("standard".to_owned())
        );
        assert_eq!(registry.generation_key_of(&child), Some(generation));
        assert!(
            registry
                .service_for(&child, "test/service")
                .unwrap()
                .is_some()
        );
        agent_runtime.shutdown().await;
        assert_eq!(disposed.load(AtomicOrdering::Relaxed), 1);
        assert!(registry.revisions_by_key.lock().unwrap().is_empty());
    }

    struct ResolverAgent {
        session_id: String,
        scope_key: u64,
        open_turn_start_seq: Option<u64>,
        last_turn: u64,
        recorded: Mutex<Option<String>>,
        appended: Mutex<Vec<Value>>,
    }

    #[async_trait]
    impl AgentPresetSelectionAgent for ResolverAgent {
        fn session_id(&self) -> String {
            self.session_id.clone()
        }
        fn scope_key(&self) -> u64 {
            self.scope_key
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

    struct Resolver(Option<Arc<dyn AgentPresetSelectionAgent>>);

    #[async_trait]
    impl AgentPresetAgentResolver for Resolver {
        async fn agent(&self, session_id: &str) -> Option<Arc<dyn AgentPresetSelectionAgent>> {
            self.0
                .as_ref()
                .filter(|agent| agent.session_id() == session_id)
                .cloned()
        }
    }

    fn remote_request(
        method: &str,
        args: dsh_prelude::serde_json::Map<String, Value>,
    ) -> InvokeRemoteRequest {
        InvokeRemoteRequest {
            namespace: "agentPresets".to_owned(),
            method: method.to_owned(),
            args,
            uplink_window: None,
            peer: PeerScope::owner(),
            signal: None,
        }
    }

    #[dsh_prelude::tokio::test]
    async fn concurrent_identical_selections_are_serialized_and_append_once() {
        let (registry, _contexts, runtime, _disposed) = registry_with_contexts().await;
        let scope_key = 9_003_u64;
        let external = registry.external_scope(scope_key);
        registry
            .bind_external(Some("standard"), scope_key)
            .await
            .unwrap();
        let agent = Arc::new(ResolverAgent {
            session_id: "session-concurrent".into(),
            scope_key,
            open_turn_start_seq: None,
            last_turn: 0,
            recorded: Mutex::new(Some("standard".into())),
            appended: Mutex::new(Vec::new()),
        });
        let mut dispatcher = TypertGatewayDispatcher::new();
        register_remote_methods(
            &mut dispatcher,
            registry.clone(),
            Arc::new(Resolver(Some(agent.clone()))),
        );
        let args = || {
            let mut args = dsh_prelude::serde_json::Map::new();
            args.insert("agentId".into(), json!("session-concurrent"));
            args.insert("agentPreset".into(), json!("a"));
            args
        };
        let (first, second) = dsh_prelude::futures::future::join(
            dispatcher.invoke(remote_request("select", args())),
            dispatcher.invoke(remote_request("select", args())),
        )
        .await;
        assert_eq!(first.unwrap(), json!("a"));
        assert_eq!(second.unwrap(), json!("a"));
        assert_eq!(agent.appended.lock().unwrap().len(), 1);
        assert!(registry.selection_locks.lock().unwrap().is_empty());
        external.close().await;
        runtime.shutdown().await;
    }

    #[dsh_prelude::tokio::test]
    async fn remote_wire_uses_agent_id_lookup_and_structured_errors() {
        let (registry, _contexts, runtime, _disposed) = registry_with_contexts().await;
        let scope_key = 9_002_u64;
        let external = registry.external_scope(scope_key);
        registry
            .bind_external(Some("standard"), scope_key)
            .await
            .unwrap();
        let agent = Arc::new(ResolverAgent {
            session_id: "session-remote".into(),
            scope_key,
            open_turn_start_seq: None,
            last_turn: 0,
            recorded: Mutex::new(Some("standard".into())),
            appended: Mutex::new(Vec::new()),
        });
        let mut dispatcher = TypertGatewayDispatcher::new();
        register_remote_methods(
            &mut dispatcher,
            registry.clone(),
            Arc::new(Resolver(Some(agent.clone()))),
        );

        let methods =
            registered_remote_methods(registry.clone(), Arc::new(Resolver(Some(agent.clone()))));
        let select = methods
            .iter()
            .find(|method| method.descriptor.method == "select")
            .expect("select registration");
        assert_eq!(select.descriptor.parameters[0].wire, "agentId");
        assert_eq!(
            select.descriptor.parameters[0].lookup.as_deref(),
            Some("agent")
        );
        assert_eq!(
            select.descriptor.scope,
            Some(ScopeDescriptor {
                context: "agent".into(),
                wire: "agentId".into(),
            })
        );

        let list = dispatcher
            .invoke(remote_request("list", dsh_prelude::serde_json::Map::new()))
            .await
            .unwrap();
        let standard = list["presets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["id"] == "standard")
            .unwrap();
        assert_eq!(standard["isDefault"], json!(true));
        assert!(standard.get("name").is_none());
        assert!(standard.get("broken").is_none());
        let mut read_args = dsh_prelude::serde_json::Map::new();
        read_args.insert("agentPreset".into(), json!("standard"));
        let document = dispatcher
            .invoke(remote_request("read", read_args))
            .await
            .unwrap();
        assert_eq!(document["agentPreset"], json!("standard"));
        assert!(document["content"].as_str().unwrap().contains("tool"));
        assert!(document.get("name").is_none());

        let mut wrong_args = dsh_prelude::serde_json::Map::new();
        wrong_args.insert("agent".into(), json!("session-remote"));
        wrong_args.insert("agentPreset".into(), json!("a"));
        let error = dispatcher
            .invoke(remote_request("select", wrong_args))
            .await
            .unwrap_err();
        assert_eq!(error.code, "gateway/arguments-invalid");

        let mut args = dsh_prelude::serde_json::Map::new();
        args.insert("agentId".into(), json!("session-remote"));
        args.insert("agentPreset".into(), json!("a"));
        let selected = dispatcher
            .invoke(remote_request("select", args))
            .await
            .unwrap();
        assert_eq!(selected, json!("a"));
        assert_eq!(agent.appended.lock().unwrap().len(), 1);

        let mut missing_agent_args = dsh_prelude::serde_json::Map::new();
        missing_agent_args.insert("agentId".into(), json!("missing-agent"));
        missing_agent_args.insert("agentPreset".into(), json!("standard"));
        let error = dispatcher
            .invoke(remote_request("select", missing_agent_args))
            .await
            .unwrap_err();
        assert_eq!(error.code, "gateway/lookup-not-found");
        assert_eq!(agent.appended.lock().unwrap().len(), 1);

        let mut read_args = dsh_prelude::serde_json::Map::new();
        read_args.insert("agentPreset".into(), json!("missing"));
        let error = dispatcher
            .invoke(remote_request("read", read_args))
            .await
            .unwrap_err();
        assert_eq!(error.code, "agent-preset/not-found");
        assert_eq!(error.details["agentPreset"], json!("missing"));
        assert!(error.details["available"].as_array().unwrap().len() >= 3);

        external.close().await;
        runtime.shutdown().await;
    }
}
