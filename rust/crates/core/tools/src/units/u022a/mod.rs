//! JSON Schema primitives and the canonical tool-registration adapter.
//!
//! The registry adapter binds authored [`ToolDefinition`] values to the staged
//! execution pipeline implemented in sibling unit `u022b`. It owns scoped
//! registration visibility, duplicate/reserved-name validation, disposal, and
//! admission snapshots; it deliberately does not define a second tool wire or
//! execution vocabulary.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use dsh_core_agent::Agent;
use dsh_core_scope::units::u041a::{ScopeGraph, ScopeKey};

use super::u022b::{
    ApprovalService as PipelineApprovalService, HarnessError, RUN_CODE_NAME, ResolvedToolSet,
    ScheduledToolDispatch, ScheduledToolPreparation, ToolBatchError, ToolBatchInput,
    ToolBatchResult, ToolDefinition, ToolExecutionInput, ToolExecutionPipeline,
    ToolExecutionResult, ToolExecutionSource, ToolExecutor, ToolExecutorUnavailableError,
    ToolResultObserver, ToolSchema,
};

pub mod js_hooks;
pub mod js_mirror;
pub mod json_schema;

pub use dsh_core_scope::units::u041a::PRESET_REGISTRATION_SCOPE_SERVICE as TOOL_REGISTRATION_SCOPE_SERVICE;

pub use json_schema::{
    JsonSchemaError, UNSUPPORTED_SCHEMA, assert_object_json_schema, assert_supported_json_schema,
    validate_json_schema_value,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct RegistrationKey {
    scope: Option<ScopeKey>,
    name: String,
    /// Offered by the root tool registry a plugin selected. It stands before
    /// every plain registration, which the root itself still sees.
    root: bool,
}

#[derive(Default)]
struct RegistryState {
    entries: HashMap<RegistrationKey, Arc<ToolDefinition>>,
    order: Vec<RegistrationKey>,
}

impl RegistryState {
    fn insert(
        &mut self,
        key: RegistrationKey,
        definition: Arc<ToolDefinition>,
    ) -> Result<(), HarnessError> {
        if self.entries.contains_key(&key) {
            let message = if key.scope.is_some() {
                format!("tool \"{}\" is already registered in this scope", key.name)
            } else {
                format!(
                    "tool \"{}\" is already registered (for a per-agent variant, register through that agent's `agent.ctx` instead)",
                    key.name
                )
            };
            return Err(HarnessError::type_error(message));
        }
        self.order.push(key.clone());
        self.entries.insert(key, definition);
        Ok(())
    }

    fn remove(&mut self, key: &RegistrationKey, definition: &Arc<ToolDefinition>) -> bool {
        let Some(existing) = self.entries.get(key) else {
            return false;
        };
        if !Arc::ptr_eq(existing, definition) {
            return false;
        }
        self.entries.remove(key);
        self.order.retain(|candidate| candidate != key);
        true
    }

    fn get(&self, name: &str, chain: &[ScopeKey]) -> Option<Arc<ToolDefinition>> {
        chain
            .iter()
            .find_map(|&scope| self.entry(Some(scope), name, true))
            .or_else(|| self.get_beneath_roots(name, chain))
    }

    fn get_beneath_roots(&self, name: &str, chain: &[ScopeKey]) -> Option<Arc<ToolDefinition>> {
        chain
            .iter()
            .find_map(|&scope| self.entry(Some(scope), name, false))
            .or_else(|| self.entry(None, name, false))
    }

    fn entry(&self, scope: Option<ScopeKey>, name: &str, root: bool) -> Option<Arc<ToolDefinition>> {
        self.entries.get(&RegistrationKey { scope, name: name.to_owned(), root }).cloned()
    }

    fn visible(&self, chain: &[ScopeKey], roots: bool) -> Vec<Arc<ToolDefinition>> {
        let mut visible = HashMap::<String, Arc<ToolDefinition>>::new();
        let mut order = Vec::<String>::new();
        for key in &self.order {
            if key.scope.is_none()
                && let Some(definition) = self.entries.get(key)
            {
                if !visible.contains_key(&key.name) {
                    order.push(key.name.clone());
                }
                visible.insert(key.name.clone(), definition.clone());
            }
        }
        for root in [false, true] {
            if root && !roots {
                break;
            }
            for &scope in chain.iter().rev() {
                for key in &self.order {
                    if key.scope == Some(scope)
                        && key.root == root
                        && let Some(definition) = self.entries.get(key)
                    {
                        if !visible.contains_key(&key.name) {
                            order.push(key.name.clone());
                        }
                        visible.insert(key.name.clone(), definition.clone());
                    }
                }
            }
        }
        order
            .into_iter()
            .filter_map(|name| visible.get(&name).cloned())
            .collect()
    }
}

fn validate_registration(definition: &ToolDefinition, root: bool) -> Result<(), HarnessError> {
    if definition.name == RUN_CODE_NAME && !root {
        return Err(HarnessError::type_error(format!(
            "tool name \"{RUN_CODE_NAME}\" is reserved for the PTC mode presentation transport and cannot be registered or shadowed"
        )));
    }
    if let Some(timeout_ms) = definition.timeout_ms
        && (!timeout_ms.is_finite() || timeout_ms <= 0.0)
    {
        return Err(HarnessError::type_error(format!(
            "tool \"{}\" timeoutMs must be a positive finite number",
            definition.name
        )));
    }
    assert_supported_json_schema(&definition.output.schema).map_err(|error| HarnessError {
        message: error.to_string(),
        code: Some(UNSUPPORTED_SCHEMA.to_owned()),
        name: Some("JsonSchemaError".to_owned()),
        reason: None,
    })?;
    Ok(())
}

/// Exact owner of one registration. Dropping the value unregisters the tool;
/// explicit [`ToolRegistration::dispose`] is available when the caller needs
/// the commit point before drop order.
pub struct ToolRegistration {
    state: Arc<RwLock<RegistryState>>,
    changed: ChangeListeners,
    key: RegistrationKey,
    definition: Arc<ToolDefinition>,
    active: Arc<AtomicBool>,
}

impl ToolRegistration {
    /// The immutable definition this registration installed.
    pub fn definition(&self) -> Arc<ToolDefinition> {
        self.definition.clone()
    }

    pub fn dispose(&mut self) {
        if self.active.swap(false, Ordering::SeqCst) {
            self.state
                .write()
                .expect("tool registry lock poisoned")
                .remove(&self.key, &self.definition);
            tell(&self.changed);
        }
    }
}

/// Listeners of a registration that came or went, called without any lock.
type ChangeListeners = Arc<std::sync::Mutex<Vec<Arc<dyn Fn() + Send + Sync>>>>;

fn tell(listeners: &ChangeListeners) {
    let listeners = listeners.lock().expect("tool change listeners poisoned").clone();
    listeners.iter().for_each(|listener| listener());
}

impl Drop for ToolRegistration {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl std::fmt::Debug for ToolRegistration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolRegistration")
            .field("name", &self.key.name)
            .field("scope", &self.key.scope)
            .finish()
    }
}

struct RegistryExecutionSource {
    state: Arc<RwLock<RegistryState>>,
    scope_graph: ScopeGraph,
    beneath_roots: bool,
}

impl ToolExecutionSource for RegistryExecutionSource {
    fn get(
        &self,
        name: &str,
        agent: Option<&Agent>,
        tool_set: Option<&ResolvedToolSet>,
    ) -> Option<Arc<ToolDefinition>> {
        let scope = agent.map(Agent::scope_key);
        if let Some(tool_set) = tool_set {
            return tool_set.get_for(name, scope.as_ref());
        }
        let chain = self.scope_graph.scope_chain_of(scope);
        let state = self.state.read().expect("tool registry lock poisoned");
        if self.beneath_roots { state.get_beneath_roots(name, &chain) } else { state.get(name, &chain) }
    }
}

/// One scope's executor selection record. Disposal retires the executor but
/// keeps the record, matching the oracle: an unavailable selection must not
/// fall through to a different executor.
struct ExecutorRecord {
    executor: RwLock<Option<Arc<dyn ToolExecutor>>>,
}

/// Exact owner of one executor selection. Dropping the value retires the
/// executor; explicit [`ToolExecutorRegistration::dispose`] is available when
/// the caller needs the commit point before drop order. The selection record
/// remains in place as unavailable until a replacement is registered, so a
/// program cannot fall through to a different executor after unload.
pub struct ToolExecutorRegistration {
    record: Arc<ExecutorRecord>,
    active: Arc<AtomicBool>,
}

impl ToolExecutorRegistration {
    pub fn dispose(&mut self) {
        if self.active.swap(false, Ordering::SeqCst)
            && let Ok(mut executor) = self.record.executor.write()
        {
            *executor = None;
        }
    }
}

impl Drop for ToolExecutorRegistration {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl std::fmt::Debug for ToolExecutorRegistration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolExecutorRegistration").finish()
    }
}

type ToolCondition = dyn Fn(&Agent) -> bool + Send + Sync;

/// Registration of one tool condition.
pub struct ToolConditionGuard {
    conditions: Arc<RwLock<HashMap<String, Arc<ToolCondition>>>>,
    name: String,
    condition: Arc<ToolCondition>,
}

impl Drop for ToolConditionGuard {
    fn drop(&mut self) {
        let mut conditions = self.conditions.write().expect("tool conditions poisoned");
        if conditions
            .get(&self.name)
            .is_some_and(|current| Arc::ptr_eq(current, &self.condition))
        {
            conditions.remove(&self.name);
        }
    }
}

/// Canonical registry adapter consumed by tool plugins.
///
/// Global registrations are visible everywhere. A scoped registration shadows
/// a global registration of the same name only for that exact scope; admission
/// snapshots remain owned by the scope they were resolved for and become
/// inert after [`ResolvedToolSet::dispose`].
#[derive(Clone)]
pub struct ToolRegistry {
    state: Arc<RwLock<RegistryState>>,
    changed: ChangeListeners,
    result_observers: Arc<std::sync::Mutex<Vec<Arc<dyn ToolResultObserver>>>>,
    execute_listeners: Arc<std::sync::Mutex<Vec<Arc<super::u022b::ExecuteListener>>>>,
    post_execute_listeners: Arc<std::sync::Mutex<Vec<Arc<super::u022b::PostExecuteListener>>>>,
    pre_execute_listeners:
        Arc<std::sync::Mutex<Vec<Arc<super::u022b::PreExecuteListener>>>>,
    approval: Arc<std::sync::Mutex<Option<Arc<dyn PipelineApprovalService>>>>,
    scope_graph: ScopeGraph,
    conditions: Arc<RwLock<HashMap<String, Arc<ToolCondition>>>>,
    guards: Arc<std::sync::Mutex<Vec<Arc<dyn super::u022b::ToolGuard>>>>,
    plugin_guards: Arc<std::sync::Mutex<Vec<Arc<dyn super::u022b::PluginToolGuards>>>>,
    root_executor: Arc<RwLock<Option<Arc<ExecutorRecord>>>>,
    scoped_executors: Arc<RwLock<HashMap<ScopeKey, Arc<ExecutorRecord>>>>,
    mirrored_event_handler: Arc<RwLock<Option<js_mirror::ToolEventHandler>>>,
    mirrored_file_intent: Arc<RwLock<Option<js_mirror::FileIntentHandler>>>,
    /// The definitions the latest admitted step offered in each scope, after
    /// availability, plan, and readiness filters.
    step_visible: Arc<RwLock<HashMap<ScopeKey, Vec<Arc<ToolDefinition>>>>>,
    tool_order: ToolOrder,
}

/// Where the unlisted tools go in a `toolOrder` list.
const UNLISTED_TOOLS: &str = "<unlisted-tools>";

/// The system prompt's `toolOrder`: the order in which a request lists its
/// tools. Without one they are sorted by name.
#[derive(Clone, Default)]
pub struct ToolOrder(Arc<std::sync::Mutex<ToolOrderState>>);

#[derive(Default)]
struct ToolOrderState {
    wanted: Option<Vec<String>>,
    /// The last list that named only known tools.
    running: Option<Vec<String>>,
    reported: bool,
}

impl ToolOrder {
    /// A list that names a tool twice, or does not say where the unlisted
    /// ones go, leaves the order as it is.
    pub fn set(&self, names: Option<Vec<String>>) -> Result<(), String> {
        if let Some(names) = &names {
            let mut seen = std::collections::HashSet::new();
            if let Some(name) = names.iter().find(|name| !seen.insert(name.as_str())) {
                return Err(format!("toolOrder lists \"{name}\" more than once"));
            }
            if !seen.contains(UNLISTED_TOOLS) {
                return Err(format!(
                    "toolOrder must contain the \"{UNLISTED_TOOLS}\" rest entry (where unlisted tools are inserted)"
                ));
            }
        }
        let mut state = self.0.lock().expect("tool order poisoned");
        if names.is_none() {
            state.running = None;
        }
        state.wanted = names;
        state.reported = false;
        Ok(())
    }

    /// Order `items`. A wanted list that names a tool outside `known` is not
    /// taken up, and is reported once.
    pub fn sort<T>(&self, items: &mut [T], known: &[&str], name: impl Fn(&T) -> &str) {
        let order = {
            let mut state = self.0.lock().expect("tool order poisoned");
            if state.wanted != state.running
                && let Some(wanted) = state.wanted.clone()
            {
                let unknown: Vec<String> = wanted
                    .iter()
                    .filter(|listed| listed.as_str() != UNLISTED_TOOLS && !known.contains(&listed.as_str()))
                    .map(|listed| format!("\"{listed}\""))
                    .collect();
                if unknown.is_empty() {
                    state.running = Some(wanted);
                } else if !state.reported {
                    state.reported = true;
                    let mut known = known.to_vec();
                    known.sort_unstable();
                    eprintln!(
                        "[tools] toolOrder update ignored, the running order stays: toolOrder lists unregistered tool{} {}; known tools: {}",
                        if unknown.len() > 1 { "s" } else { "" },
                        unknown.join(", "),
                        known.join(", "),
                    );
                }
            }
            state.running.clone()
        };
        let place = |item: &T| {
            order.as_ref().map_or(0, |order| {
                order.iter().position(|listed| listed.as_str() == name(item))
                    .or_else(|| order.iter().position(|listed| listed.as_str() == UNLISTED_TOOLS))
                    .unwrap_or(order.len())
            })
        };
        items.sort_by(|left, right| {
            place(left).cmp(&place(right)).then_with(|| name(left).encode_utf16().cmp(name(right).encode_utf16()))
        });
    }
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolRegistry {
    pub fn register_in_context(
        &self,
        ctx: &dsh_cordis::Context,
        definition: Arc<ToolDefinition>,
    ) -> Result<ToolRegistration, HarnessError> {
        match ctx.get::<ScopeKey>(TOOL_REGISTRATION_SCOPE_SERVICE) {
            Some(scope) => self.register_scoped(*scope, definition),
            None => self.register(definition),
        }
    }

    pub fn new() -> Self {
        Self::with_scope_graph(ScopeGraph::new())
    }

    /// Bind the registry to a shared scope graph so executor selection walks
    /// the same parent chain as the rest of the composition.
    pub fn with_scope_graph(scope_graph: ScopeGraph) -> Self {
        Self {
            state: Arc::new(RwLock::new(RegistryState::default())),
            changed: Arc::default(),
            result_observers: Arc::new(std::sync::Mutex::new(Vec::new())),
            execute_listeners: Arc::new(std::sync::Mutex::new(Vec::new())),
            post_execute_listeners: Arc::new(std::sync::Mutex::new(Vec::new())),
            pre_execute_listeners: Arc::new(std::sync::Mutex::new(Vec::new())),
            approval: Arc::new(std::sync::Mutex::new(None)),
            scope_graph,
            guards: Arc::default(),
            plugin_guards: Arc::default(),
            conditions: Arc::default(),
            root_executor: Arc::new(RwLock::new(None)),
            scoped_executors: Arc::new(RwLock::new(HashMap::new())),
            mirrored_event_handler: Arc::new(RwLock::new(None)),
            mirrored_file_intent: Arc::new(RwLock::new(None)),
            step_visible: Arc::default(),
            tool_order: ToolOrder::default(),
        }
    }

    /// Take the order of the tools from `order`, which its owner may change.
    #[must_use]
    pub fn with_tool_order(mut self, order: ToolOrder) -> Self {
        self.tool_order = order;
        self
    }

    pub fn tool_order(&self) -> &ToolOrder {
        &self.tool_order
    }

    /// Record the definitions a step admitted in `scope`. Tool admission runs
    /// before prompt assembly, so the step's prompt sections read this set.
    ///
    /// @param scope the admitting agent's scope.
    /// @param tools the step's visible definitions.
    pub fn record_step_visible(&self, scope: ScopeKey, tools: Vec<Arc<ToolDefinition>>) {
        self.step_visible
            .write()
            .expect("step visible tools poisoned")
            .insert(scope, tools);
    }

    /// Drop the recorded step set of a scope whose agent is gone.
    ///
    /// @param scope the disposed agent's scope.
    pub fn forget_step_visible(&self, scope: ScopeKey) {
        self.step_visible
            .write()
            .expect("step visible tools poisoned")
            .remove(&scope);
    }

    /// Definitions that executor prompt sections describe: the latest admitted
    /// step's set for `scope`, or every definition in scope before any step.
    ///
    /// @param scope the assembling scope.
    /// @returns the definitions to render.
    pub fn prompt_definitions(&self, scope: Option<ScopeKey>) -> Vec<Arc<ToolDefinition>> {
        if let Some(scope) = scope
            && let Some(tools) = self
                .step_visible
                .read()
                .expect("step visible tools poisoned")
                .get(&scope)
        {
            return tools.clone();
        }
        self.definitions(scope)
    }

    /// Offer the named tool only to agents that pass `available`. Dropping the
    /// returned guard removes the condition.
    pub fn register_condition(
        &self,
        name: &str,
        available: impl Fn(&Agent) -> bool + Send + Sync + 'static,
    ) -> ToolConditionGuard {
        let condition: Arc<ToolCondition> = Arc::new(available);
        self.conditions
            .write()
            .expect("tool conditions poisoned")
            .insert(name.to_owned(), condition.clone());
        ToolConditionGuard {
            conditions: self.conditions.clone(),
            name: name.to_owned(),
            condition,
        }
    }

    /// Whether the agent's next step may use the named tool.
    pub fn available(&self, name: &str, agent: &Agent) -> bool {
        let condition = self
            .conditions
            .read()
            .expect("tool conditions poisoned")
            .get(name)
            .cloned();
        condition.is_none_or(|available| available(agent))
    }

    /// The scope graph backing scoped executor selection.
    pub fn scope_graph(&self) -> ScopeGraph {
        self.scope_graph.clone()
    }

    /// Install the application owner of Host events raised by mirrored tools.
    pub fn install_mirrored_event_handler(&self, handler: js_mirror::ToolEventHandler) {
        *self
            .mirrored_event_handler
            .write()
            .expect("tool event handler lock poisoned") = Some(handler);
    }

    pub fn install_mirrored_file_intent_handler(&self, handler: js_mirror::FileIntentHandler) {
        *self
            .mirrored_file_intent
            .write()
            .expect("file intent handler lock poisoned") = Some(handler);
    }

    /// Observe every authoritative final result from pipelines constructed by
    /// this registry. Observer registration is an effect of the registry, just
    /// as tool registration is.
    /// Wrap tool body dispatch in every pipeline this registry constructs,
    /// including pipelines built before the call. This is the native
    /// counterpart of a global `tools/execute` listener.
        #[cfg(test)]
    pub(crate) fn pre_execute_listener_count(&self) -> usize {
        self.pre_execute_listener_len()
    }

    pub(crate) fn pre_execute_listener_len(&self) -> usize {
        self.pre_execute_listeners
            .lock()
            .expect("tool registry pre-execute listeners poisoned")
            .len()
    }

        /// Attach one registry-shared pre-execute listener, cloned into every
    /// pipeline this registry constructs — including pipelines built before
    /// the call through the shared vector. This is the native end of the
    /// oracle `tools/pre-execute` waterfall plane.
    pub fn add_pre_execute_listener(&self, listener: Arc<super::u022b::PreExecuteListener>) {
        self.pre_execute_listeners
            .lock()
            .expect("tool registry pre-execute listeners poisoned")
            .push(listener);
    }

    pub fn add_execute_listener(&self, listener: Arc<super::u022b::ExecuteListener>) {
        self.execute_listeners
            .lock()
            .expect("tool registry execute listeners poisoned")
            .push(listener);
    }

    /// Like [`Self::add_execute_listener`], but around the listeners already there.
    pub fn prepend_execute_listener(&self, listener: Arc<super::u022b::ExecuteListener>) {
        self.execute_listeners
            .lock()
            .expect("tool registry execute listeners poisoned")
            .insert(0, listener);
    }

    /// Attach one post-execute listener to every pipeline of this registry.
    pub fn add_post_execute_listener(&self, listener: Arc<super::u022b::PostExecuteListener>) {
        self.post_execute_listeners
            .lock()
            .expect("tool registry post-execute listeners poisoned")
            .push(listener);
    }

    /// Like [`Self::add_post_execute_listener`], but ahead of the listeners
    /// already there, so it decides on what they have accepted.
    pub fn prepend_post_execute_listener(&self, listener: Arc<super::u022b::PostExecuteListener>) {
        self.post_execute_listeners
            .lock()
            .expect("tool registry post-execute listeners poisoned")
            .insert(0, listener);
    }

    /// Withdraw a listener of the post-execute waterfall.
    pub fn remove_post_execute_listener(&self, listener: &Arc<super::u022b::PostExecuteListener>) {
        self.post_execute_listeners
            .lock()
            .expect("tool registry post-execute listeners poisoned")
            .retain(|existing| !Arc::ptr_eq(existing, listener));
    }

    /// Withdraw a listener added with [`Self::add_execute_listener`].
    pub fn remove_execute_listener(&self, listener: &Arc<super::u022b::ExecuteListener>) {
        self.execute_listeners
            .lock()
            .expect("tool registry execute listeners poisoned")
            .retain(|existing| !Arc::ptr_eq(existing, listener));
    }

    /// Attach one deny-only guard to every pipeline of this registry, including
    /// pipelines built before the call.
    pub fn add_guard(&self, guard: Arc<dyn super::u022b::ToolGuard>) {
        self.guards.lock().expect("tool registry guards poisoned").push(guard);
    }

    /// Attach the guards of plugins to every pipeline of this registry,
    /// including pipelines built before the call.
    pub fn add_plugin_guards(&self, guards: Arc<dyn super::u022b::PluginToolGuards>) {
        self.plugin_guards.lock().expect("tool registry plugin guards poisoned").push(guards);
    }

    pub fn add_result_observer(&self, observer: Arc<dyn ToolResultObserver>) {
        self.result_observers
            .lock()
            .expect("tool registry observers poisoned")
            .push(observer);
    }

    /// Install the deployment approval service consulted when a pre-execute
    /// listener returns `ask`. Pipelines constructed after installation clone
    /// the service handle; accepted invocations retain it through settlement.
    pub fn set_approval(&self, approval: Option<Arc<dyn PipelineApprovalService>>) {
        *self
            .approval
            .lock()
            .expect("tool registry approval poisoned") = approval;
    }

    /// Call `listener` after each registration and each removal, as long as
    /// the registry lives.
    pub fn on_change(&self, listener: Arc<dyn Fn() + Send + Sync>) {
        self.changed.lock().expect("tool change listeners poisoned").push(listener);
    }

    /// Register one canonical definition globally.
    pub fn register(
        &self,
        definition: Arc<ToolDefinition>,
    ) -> Result<ToolRegistration, HarnessError> {
        self.register_inner(None, definition, false)
    }

    /// Register one canonical definition for one exact execution scope.
    pub fn register_scoped(
        &self,
        scope: ScopeKey,
        definition: Arc<ToolDefinition>,
    ) -> Result<ToolRegistration, HarnessError> {
        self.register_inner(Some(scope), definition, false)
    }

    /// Offer one entry of the root registry `scope` selected. Only a root may
    /// name its entry `run_code`.
    pub fn register_root_entry(
        &self,
        scope: ScopeKey,
        definition: Arc<ToolDefinition>,
    ) -> Result<ToolRegistration, HarnessError> {
        self.register_inner(Some(scope), definition, true)
    }

    fn register_inner(
        &self,
        scope: Option<ScopeKey>,
        definition: Arc<ToolDefinition>,
        root: bool,
    ) -> Result<ToolRegistration, HarnessError> {
        validate_registration(&definition, root)?;
        let key = RegistrationKey {
            scope,
            name: definition.name.clone(),
            root,
        };
        self.state
            .write()
            .expect("tool registry lock poisoned")
            .insert(key.clone(), definition.clone())?;
        tell(&self.changed);
        Ok(ToolRegistration {
            state: self.state.clone(),
            changed: self.changed.clone(),
            key,
            definition,
            active: Arc::new(AtomicBool::new(true)),
        })
    }

    /// Read the nearest visible definition, then fall back to the global layer.
    pub fn get(&self, name: &str, scope: Option<ScopeKey>) -> Option<Arc<ToolDefinition>> {
        let chain = self.scope_graph.scope_chain_of(scope);
        self.state
            .read()
            .expect("tool registry lock poisoned")
            .get(name, &chain)
    }

    /// The visible definitions across the scope chain, with scoped shadowing applied.
    pub fn definitions(&self, scope: Option<ScopeKey>) -> Vec<Arc<ToolDefinition>> {
        let chain = self.scope_graph.scope_chain_of(scope);
        self.state
            .read()
            .expect("tool registry lock poisoned")
            .visible(&chain, true)
    }

    /// What a root registry of `scope` sees: every definition but the entries
    /// roots offer.
    pub fn definitions_beneath_roots(&self, scope: Option<ScopeKey>) -> Vec<Arc<ToolDefinition>> {
        let chain = self.scope_graph.scope_chain_of(scope);
        self.state
            .read()
            .expect("tool registry lock poisoned")
            .visible(&chain, false)
    }

    /// Model-facing schemas for the visible definitions, already stripped of
    /// execution callbacks and execution-only metadata by [`ToolDefinition::schema`].
    pub fn schemas(&self, scope: Option<ScopeKey>) -> Vec<ToolSchema> {
        self.definitions(scope)
            .iter()
            .map(|definition| definition.schema())
            .collect()
    }

    /// Capture admission for one exact scope. The snapshot is closed with the
    /// owning step or batch through [`ResolvedToolSet::dispose`].
    pub fn resolve(&self, scope: Option<ScopeKey>) -> ResolvedToolSet {
        ResolvedToolSet::for_owner(self.definitions(scope), scope)
    }

    /// Capture admission for the agent's exact execution scope.
    pub fn resolve_for_agent(&self, agent: &Agent) -> ResolvedToolSet {
        self.resolve(Some(agent.scope_key()))
    }

    /// Construct the canonical staged pipeline bound to this registry's live
    /// execution source. Policy listeners and guards are intentionally owned
    /// by the returned pipeline value.
    pub fn execution_pipeline(&self) -> ToolExecutionPipeline {
        let mut pipeline = ToolExecutionPipeline::with_source(
            ResolvedToolSet::empty(),
            Arc::new(RegistryExecutionSource {
                state: self.state.clone(),
                scope_graph: self.scope_graph.clone(),
                beneath_roots: false,
            }),
        );
        pipeline.use_result_observers(self.result_observers.clone());
        pipeline.use_registry_guards(self.guards.clone());
        pipeline.use_registry_plugin_guards(self.plugin_guards.clone());
        pipeline.use_registry_execute_listeners(self.execute_listeners.clone());
        pipeline.use_registry_post_execute_listeners(self.post_execute_listeners.clone());
        pipeline.use_registry_pre_execute_listeners(self.pre_execute_listeners.clone());
        pipeline.set_approval(
            self.approval
                .lock()
                .expect("tool registry approval poisoned")
                .clone(),
        );
        pipeline
    }

    /// Like [`Self::execution_pipeline`], with the registry's live execution
    /// source passed through `wrap` so an executor can restrict or extend
    /// which definitions a call resolves (the PTC executor adds its
    /// `run_code` transport and rejects direct calls to other tools).
    pub fn execution_pipeline_wrapping(
        &self,
        wrap: impl FnOnce(Arc<dyn ToolExecutionSource>) -> Arc<dyn ToolExecutionSource>,
    ) -> ToolExecutionPipeline {
        let base: Arc<dyn ToolExecutionSource> = Arc::new(RegistryExecutionSource {
            state: self.state.clone(),
            scope_graph: self.scope_graph.clone(),
            beneath_roots: false,
        });
        let mut pipeline = ToolExecutionPipeline::with_source(ResolvedToolSet::empty(), wrap(base));
        pipeline.use_result_observers(self.result_observers.clone());
        pipeline.use_registry_guards(self.guards.clone());
        pipeline.use_registry_plugin_guards(self.plugin_guards.clone());
        pipeline.use_registry_execute_listeners(self.execute_listeners.clone());
        pipeline.use_registry_post_execute_listeners(self.post_execute_listeners.clone());
        pipeline.use_registry_pre_execute_listeners(self.pre_execute_listeners.clone());
        pipeline.set_approval(
            self.approval
                .lock()
                .expect("tool registry approval poisoned")
                .clone(),
        );
        pipeline
    }

    /// Provide the executor for one scope; an unscoped (`None`) contribution
    /// is the deployment default. Only one live executor may be registered in
    /// each scope. Disposal retires the executor without falling through to a
    /// different one, matching oracle `tools.setExecutor()`.
    pub fn set_executor(
        &self,
        scope: Option<ScopeKey>,
        executor: Arc<dyn ToolExecutor>,
    ) -> Result<ToolExecutorRegistration, HarnessError> {
        let record = Arc::new(ExecutorRecord {
            executor: RwLock::new(Some(executor)),
        });
        match scope {
            Some(scope) => {
                let mut scoped = self
                    .scoped_executors
                    .write()
                    .expect("scoped executor lock poisoned");
                if let Some(existing) = scoped.get(&scope)
                    && existing
                        .executor
                        .read()
                        .expect("executor record lock poisoned")
                        .is_some()
                {
                    return Err(HarnessError::type_error(
                        "Only one tool executor may be registered in each scope",
                    ));
                }
                scoped.insert(scope, record.clone());
            }
            None => {
                let mut root = self
                    .root_executor
                    .write()
                    .expect("root executor lock poisoned");
                if let Some(existing) = root.as_ref()
                    && existing
                        .executor
                        .read()
                        .expect("executor record lock poisoned")
                        .is_some()
                {
                    return Err(HarnessError::type_error(
                        "Only one tool executor may be registered in each scope",
                    ));
                }
                *root = Some(record.clone());
            }
        }
        Ok(ToolExecutorRegistration {
            record,
            active: Arc::new(AtomicBool::new(true)),
        })
    }

    /// Resolve the nearest scoped provider walking the scope parent chain, or
    /// the deployment default. Throws [`ToolExecutorUnavailableError`] when the
    /// selection is missing or unloaded, exactly as the oracle does.
    pub fn select_executor(
        &self,
        scope: Option<ScopeKey>,
    ) -> Result<Arc<dyn ToolExecutor>, HarnessError> {
        let record = if scope.is_some() {
            let chain = self.scope_graph.scope_chain_of(scope);
            let scoped = self
                .scoped_executors
                .read()
                .expect("scoped executor lock poisoned");
            let mut found = None;
            for key in chain {
                if let Some(record) = scoped.get(&key) {
                    found = Some(record.clone());
                    break;
                }
            }
            drop(scoped);
            match found {
                Some(record) => Some(record),
                None => self
                    .root_executor
                    .read()
                    .expect("root executor lock poisoned")
                    .clone(),
            }
        } else {
            self.root_executor
                .read()
                .expect("root executor lock poisoned")
                .clone()
        };
        let executor = record.and_then(|record| {
            record
                .executor
                .read()
                .expect("executor record lock poisoned")
                .clone()
        });
        executor.ok_or_else(|| ToolExecutorUnavailableError.into_harness_error())
    }

    /// Delegate a raw call batch to its Agent's provider or the deployment
    /// default. Selection happens at dispatch; accepted batches settle through
    /// that provider even if it unloads, matching oracle `tools.execute()`.
    pub async fn execute_batch(
        &self,
        input: ToolBatchInput,
    ) -> Result<ToolBatchResult, ToolBatchError> {
        let scope = input.agent.as_ref().map(|agent| agent.scope_key());
        let executor = self
            .select_executor(scope)
            .map_err(ToolBatchError::Unavailable)?;
        executor.execute(input).await
    }

    /// Execute one input through a fresh policy-empty canonical pipeline.
    /// Hosts that install pre/execute/post listeners or guards should create
    /// one [`Self::execution_pipeline`] and drive the same three stages.
    pub async fn execute_input(&self, input: ToolExecutionInput) -> ToolExecutionResult {
        Self::run(self.execution_pipeline(), input).await
    }

    /// Run a call a root registry makes of a tool it sees, which its own entry
    /// may shadow.
    pub async fn execute_beneath_roots(&self, input: ToolExecutionInput) -> ToolExecutionResult {
        let pipeline = self.execution_pipeline_wrapping(|_| {
            Arc::new(RegistryExecutionSource {
                state: self.state.clone(),
                scope_graph: self.scope_graph.clone(),
                beneath_roots: true,
            })
        });
        Self::run(pipeline, input).await
    }

    async fn run(pipeline: ToolExecutionPipeline, input: ToolExecutionInput) -> ToolExecutionResult {
        let pipeline = Arc::new(pipeline);
        match pipeline.prepare(input).await {
            ScheduledToolPreparation::Dispatch { exec } => {
                let outcome = pipeline.dispatch(exec.clone()).await;
                pipeline.complete(exec, outcome).await
            }
            ScheduledToolPreparation::PostResult { exec, result } => {
                pipeline
                    .complete(exec, ScheduledToolDispatch::PostResult { result })
                    .await
            }
            ScheduledToolPreparation::FinalResult { exec, result } => {
                pipeline
                    .complete(exec, ScheduledToolDispatch::FinalResult { result })
                    .await
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_follow_the_tool_order_and_a_wrong_list_keeps_the_running_one() {
        let order = super::ToolOrder::default();
        let known = ["bash", "edit", "read", "write"];
        let sorted = |order: &super::ToolOrder| {
            let mut names = ["write", "read", "edit", "bash"];
            order.sort(&mut names, &known, |name| name);
            names
        };
        let list = |names: &[&str]| Some(names.iter().map(|name| (*name).to_owned()).collect());
        assert_eq!(sorted(&order), ["bash", "edit", "read", "write"]);
        order.set(list(&["read", "<unlisted-tools>", "bash"])).unwrap();
        assert_eq!(sorted(&order), ["read", "edit", "write", "bash"]);
        assert_eq!(order.set(list(&["read"])).unwrap_err(), "toolOrder must contain the \"<unlisted-tools>\" rest entry (where unlisted tools are inserted)");
        assert_eq!(order.set(list(&["read", "read"])).unwrap_err(), "toolOrder lists \"read\" more than once");
        order.set(list(&["absent", "<unlisted-tools>"])).unwrap();
        assert_eq!(sorted(&order), ["read", "edit", "write", "bash"]);
        order.set(None).unwrap();
        assert_eq!(sorted(&order), ["bash", "edit", "read", "write"]);
    }
    use crate::units::u022b::{ContentBlock, DefineToolOptions, ToolSignal, define_tool};
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::ids::SessionId;
    use dsh_core::session_header::SessionHeader;
    use dsh_core_agent::units::u031b::AgentOptions;
    use dsh_core_session::units::u023a::LiveSession;
    use dsh_prelude::serde_json::{Value, json};

    fn echo_definition() -> Arc<ToolDefinition> {
        Arc::new(
            define_tool(DefineToolOptions {
                name: "echo".into(),
                description: "Echo text".into(),
                parameters: json!({
                    "text": { "type": "string", "required": true }
                }),
                output_schema: json!({ "type": "string" }),
                render: Arc::new(|_args, value| {
                    Ok(vec![ContentBlock::text_block(
                        value.as_str().expect("validated string").to_owned(),
                    )])
                }),
                presentation_meta: None,
                defer_loading: None,
                timeout_ms: None,
                is_concurrency_safe: None,
                execute: Arc::new(|args, _exec| {
                    Box::pin(async move { Ok(args.get("text").cloned().expect("validated text")) })
                }),
                project_content: None,
                finalize_content: None,
                present_call: None,
                present_result: None,
            })
            .expect("echo definition"),
        )
    }

    fn agent(id: &str) -> Arc<Agent> {
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from(id),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        };
        let session = LiveSession::new(header, vec![]).expect("live session");
        Agent::compose(session, AgentOptions::default()).expect("agent")
    }

    #[test]
    fn registration_validates_reserved_names_and_disposes_exact_owner() {
        let registry = ToolRegistry::new();
        let echo = echo_definition();
        let registration = registry.register(echo.clone()).expect("register echo");
        let duplicate = registry.register(echo).expect_err("duplicate rejected");
        assert_eq!(
            duplicate.message,
            "tool \"echo\" is already registered (for a per-agent variant, register through that agent's `agent.ctx` instead)"
        );
        assert!(registry.get("echo", None).is_some());
        drop(registration);
        assert!(registry.get("echo", None).is_none());
    }

    #[test]
    fn schema_projection_uses_the_canonical_llm_wire_shape() {
        let registry = ToolRegistry::new();
        let _registration = registry.register(echo_definition()).expect("register");
        let schemas = registry.schemas(None);
        assert_eq!(schemas.len(), 1);
        assert_eq!(
            dsh_prelude::serde_json::to_value(&schemas[0]).expect("serialize schema"),
            json!({
                "name": "echo",
                "description": "Echo text",
                "parameters": {
                    "type": "object",
                    "properties": { "text": { "type": "string" } },
                    "required": ["text"]
                }
            })
        );
    }

    #[dsh_prelude::tokio::test]
    async fn registered_tool_executes_through_real_agent_scoped_pipeline() {
        let registry = ToolRegistry::new();
        let _registration = registry.register(echo_definition()).expect("register");
        let agent = agent("tool-contract-agent");
        let admission = registry.resolve_for_agent(&agent);
        let pipeline = Arc::new(registry.execution_pipeline());
        let mut input = ToolExecutionInput::root(
            "call-1",
            "echo",
            json!({ "text": "hello" }),
            ToolSignal::new(),
        );
        input.agent = Some(agent);
        input.tool_set = Some(admission);

        let result = pipeline.prepare(input).await;
        let ScheduledToolPreparation::Dispatch { exec } = result else {
            panic!("expected dispatch")
        };
        let outcome = pipeline.dispatch(exec.clone()).await;
        let result = pipeline.complete(exec, outcome).await;

        assert!(!result.is_error);
        assert_eq!(result.value, Some(Value::String("hello".into())));
        assert_eq!(
            dsh_prelude::serde_json::to_value(&result.content).expect("serialize content"),
            json!([{ "type": "text", "text": "hello" }])
        );
    }

    use crate::units::u022b::contracts::ToolRunContext;
    use crate::units::u022b::pipeline::{ExecuteListener, ExecuteOutput, Next, WaterfallListener};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingExecute(AtomicUsize);

    impl WaterfallListener<ToolRunContext, ExecuteOutput> for CountingExecute {
        fn call<'a>(
            &'a self,
            _input: &'a ToolRunContext,
            next: Next<'a, ExecuteOutput>,
        ) -> crate::units::u022b::BoxFuture<'a, ExecuteOutput> {
            self.0.fetch_add(1, Ordering::SeqCst);
            next.run()
        }
    }

    async fn run_echo(
        registry: &ToolRegistry,
        pipeline: &Arc<ToolExecutionPipeline>,
        id: &str,
    ) -> Value {
        let agent = agent(id);
        let mut input =
            ToolExecutionInput::root(id, "echo", json!({ "text": id }), ToolSignal::new());
        input.tool_set = Some(registry.resolve_for_agent(&agent));
        input.agent = Some(agent);
        let ScheduledToolPreparation::Dispatch { exec } = pipeline.prepare(input).await else {
            panic!("expected dispatch")
        };
        let outcome = pipeline.dispatch(exec.clone()).await;
        pipeline.complete(exec, outcome).await.value.expect("echo value")
    }

    /// Registry-level execute listeners wrap pipelines constructed before the
    /// listener was added (the `tools/execute` global-listener contract the
    /// checkpoint policy relies on), and stop wrapping once withdrawn.
    #[dsh_prelude::tokio::test]
    async fn registry_execute_listener_wraps_existing_pipelines_until_removed() {
        let registry = ToolRegistry::new();
        let _registration = registry.register(echo_definition()).expect("register");
        let pipeline = Arc::new(registry.execution_pipeline());
        let counter = Arc::new(CountingExecute(AtomicUsize::new(0)));
        let listener: Arc<ExecuteListener> = counter.clone();

        assert_eq!(run_echo(&registry, &pipeline, "before").await, json!("before"));
        assert_eq!(counter.0.load(Ordering::SeqCst), 0);

        registry.add_execute_listener(listener.clone());
        assert_eq!(run_echo(&registry, &pipeline, "during").await, json!("during"));
        assert_eq!(counter.0.load(Ordering::SeqCst), 1);

        registry.remove_execute_listener(&listener);
        assert_eq!(run_echo(&registry, &pipeline, "after").await, json!("after"));
        assert_eq!(counter.0.load(Ordering::SeqCst), 1);
    }

    #[dsh_prelude::tokio::test]
    async fn preset_parent_routes_schema_admission_and_execution() {
        let registry = ToolRegistry::new();
        let agent = agent("scoped-preset-agent");
        let scope = Some(agent.scope_key());
        let preset = ScopeKey::new();
        let graph = registry.scope_graph();
        let binding = graph
            .bind_dynamic_scope_parent(agent.scope_key(), Arc::new(move || Some(preset)))
            .unwrap();
        let _registration = registry
            .register_scoped(preset, echo_definition())
            .expect("register");
        assert!(registry.schemas(None).is_empty());
        assert_eq!(registry.schemas(scope)[0].name, "echo");
        assert!(registry.get("echo", scope).is_some());
        let admission = registry.resolve_for_agent(&agent);
        let pipeline = Arc::new(registry.execution_pipeline());
        let mut input = ToolExecutionInput::root(
            "preset-echo",
            "echo",
            json!({ "text": "routed" }),
            ToolSignal::new(),
        );
        input.agent = Some(agent);
        for snapshot in [None, Some(admission)] {
            input.tool_set = snapshot;
            let ScheduledToolPreparation::Dispatch { exec } = pipeline.prepare(input.clone()).await
            else {
                panic!("expected dispatch through preset parent");
            };
            let outcome = pipeline.dispatch(exec.clone()).await;
            assert_eq!(
                pipeline.complete(exec, outcome).await.value,
                Some(json!("routed"))
            );
        }
        drop(binding);
        assert!(registry.schemas(scope).is_empty());
    }
}
