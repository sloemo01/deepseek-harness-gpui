//! Production subagent service composition over the canonical live Agent plane.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use dsh_api_session_controller::units::u002::composer::{
    AgentTurnComposer, TurnCompositionServices,
};
use dsh_bundle_headless::units::u103a::runner::HeadlessTreeWork;
use dsh_core::ids::{SessionId, SessionLogOffset};
use dsh_core::session_header::SessionOrigin;
use dsh_core_agent::units::u031b::{AgentOptions, AgentRuntimeStatus};
use dsh_core_agent::{Agent, LiveAgentRegistry, UserMessage};
use dsh_core_session::units::u023a::build_fork_seed_events;
use dsh_core_session::{SESSION_FORMAT_VERSION, SessionHeader};
use dsh_llm_llm::units::u085a::types::ContentBlock;
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};
use dsh_session_session_persistence::SessionPersistenceRuntime;
use dsh_api_session_controller::units::u002::presets::{BoundPresetScope, bind_child_preset_scope};
use dsh_core_scope::units::u041a::ScopeKey;
use dsh_core_session::units::u023a::SessionEventInput;
use dsh_subagent_subagent::units::u021a::{
    ContinuableSubagentDescriptorInput, DelegatedPolicyOverrides, SubagentDescriptorData,
    descriptor_append_payload, fold_subagent_descriptor, fresh_child_policy_events, snapshot_subagent_descriptor,
    CatalogReadError, ListDescendantsError, SiblingNameReservations, SubagentCatalogEntry,
    SubagentCatalogState, agent_address, catalog_names, establish_catalog_child_data,
    SubagentResult, create_agent_message, create_settlement_message, epoch_stop_reason,
    final_assistant_output, join_agent_path, list_descendants_with, resolve_agent_path_with,
    with_result_delivery_guidance,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct SubagentProviderCapabilities {
    pub agent_options: bool,
    pub agent_preset: bool,
    pub output_schema: bool,
    pub depth_limit: bool,
}

#[derive(Clone, Debug)]
pub struct SubagentProviderDescriptor {
    pub name: String,
    pub capabilities: SubagentProviderCapabilities,
    pub inherits_parent_context: bool,
}

impl SubagentProviderDescriptor {
    pub fn spawn(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            capabilities: SubagentProviderCapabilities {
                agent_options: true,
                agent_preset: true,
                output_schema: true,
                depth_limit: true,
            },
            inherits_parent_context: false,
        }
    }

    pub fn fork(name: impl Into<String>) -> Self {
        let mut provider = Self::spawn(name);
        provider.capabilities.agent_preset = false;
        provider.inherits_parent_context = true;
        provider
    }
}

struct ChildRecord {
    agent: Arc<Agent>,
    parent: Arc<Agent>,
    root_id: SessionId,
    label: String,
    /// Sibling-unique name recorded in the creator's catalog.
    name: String,
    /// Slash-separated names from the root; `None` below an unnamed creator.
    path: Option<String>,
    settled: AtomicBool,
    /// Event count at which the current run of work began.
    output_start: AtomicUsize,
    /// Event count when the child last messaged its parent.
    messaged_parent_at: Mutex<Option<usize>>,
    _composer: Arc<AgentTurnComposer>,
    /// Keeps the child's agent-preset binding alive until the record drops.
    _preset_scope: Option<BoundPresetScope>,
}

impl ChildRecord {
    /// Output and stop reason of the work since `output_start`.
    fn result(&self) -> SubagentResult {
        let events = self.agent.events();
        let epoch = events
            .get(self.output_start.load(Ordering::SeqCst)..)
            .unwrap_or_default();
        SubagentResult {
            output: final_assistant_output(epoch).unwrap_or_default(),
            structured: None,
            diagnostic: None,
            stop_reason: epoch_stop_reason(epoch),
        }
    }

    /// Whether messaging the parent was the child's last action: no tool call
    /// or claimed input followed the message.
    fn closed_with_message(&self) -> bool {
        let sent = *self
            .messaged_parent_at
            .lock()
            .expect("subagent message mark poisoned");
        sent.is_some_and(|sent| {
            !self.agent.events().iter().skip(sent).any(|event| {
                event.kind == "tool/call"
                    || event.kind == "agent/inbox/spliced"
                        && event.data.get("removedCount").and_then(Value::as_u64) > Some(0)
            })
        })
    }
}

fn content_blocks(content: Value) -> Result<Vec<ContentBlock>, String> {
    let blocks = match content {
        Value::String(text) => json!([{ "type": "text", "text": text }]),
        Value::Array(_) => content,
        other => json!([{ "type": "text", "text": other.to_string() }]),
    };
    dsh_prelude::serde_json::from_value(blocks).map_err(|error| error.to_string())
}

fn durable_message(message: &impl dsh_prelude::serde::Serialize) -> Result<UserMessage, String> {
    let value = dsh_prelude::serde_json::to_value(message).map_err(|error| error.to_string())?;
    UserMessage::from_value(value).map_err(|error| error.to_string())
}

/// Why a person's message did not reach a child.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubagentPromptError {
    /// The child's record does not allow more work.
    NotResumable,
    /// The session is not a child of a live conversation.
    Unauthorized,
    /// The child cannot take the message now.
    Unavailable(String),
}

/// Installs the host's turn composer on a child agent.
pub type ChildComposer = Arc<dyn Fn(Arc<Agent>) -> Option<Arc<AgentTurnComposer>> + Send + Sync>;

/// The session storage and turn composition of the host that owns the live
/// conversations. Children must use both, so their sessions are attached to
/// the host's projections and their turns run like their parent's.
struct SubagentHost {
    persistence: SessionPersistenceRuntime,
    composer: ChildComposer,
}

/// Native activation-owned subagent service. Tree membership is keyed by the
/// exact live `Arc<Agent>` allocations in the canonical registry; callers
/// cannot forge ownership with only a session id.
pub struct NativeSubagentService {
    agents: LiveAgentRegistry,
    persistence: SessionPersistenceRuntime,
    turn_composition: TurnCompositionServices,
    host: OnceLock<SubagentHost>,
    max_depth: AtomicUsize,
    max_active: AtomicUsize,
    providers: Mutex<HashMap<String, SubagentProviderDescriptor>>,
    children: Mutex<HashMap<String, Arc<ChildRecord>>>,
    names: SiblingNameReservations<String>,
    start_lock: dsh_prelude::tokio::sync::Mutex<()>,
    observers: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
    /// Whether the approval capability is composed; a delegated child then
    /// runs under the pinned `never` approval policy.
    approval_pinned: AtomicBool,
}

/// Serializable tree-membership facts for one live child, mirrored across the
/// JS bridge so worker projections can answer oracle-synchronous tree reads.
#[derive(Clone, Debug)]
pub struct SubagentChildLink {
    pub child_id: String,
    pub parent_id: String,
    pub root_id: String,
    pub ancestors: Vec<String>,
    pub name: String,
    pub path: Option<String>,
}

impl NativeSubagentService {
    pub fn new(
        agents: LiveAgentRegistry,
        persistence: SessionPersistenceRuntime,
        turn_composition: TurnCompositionServices,
        max_depth: usize,
        max_active: usize,
    ) -> Arc<Self> {
        Arc::new(Self {
            agents,
            persistence,
            turn_composition,
            host: OnceLock::new(),
            max_depth: AtomicUsize::new(max_depth),
            max_active: AtomicUsize::new(max_active),
            providers: Mutex::new(HashMap::new()),
            children: Mutex::new(HashMap::new()),
            names: SiblingNameReservations::default(),
            start_lock: dsh_prelude::tokio::sync::Mutex::new(()),
            observers: Mutex::new(Vec::new()),
            approval_pinned: AtomicBool::new(false),
        })
    }

    /// Run later children on the host's session storage and turn composition.
    pub fn bind_host(
        &self,
        persistence: SessionPersistenceRuntime,
        composer: ChildComposer,
    ) -> Result<(), String> {
        self.host
            .set(SubagentHost {
                persistence,
                composer,
            })
            .map_err(|_| "subagent host already bound".to_owned())
    }

    fn persistence(&self) -> &SessionPersistenceRuntime {
        self.host
            .get()
            .map_or(&self.persistence, |host| &host.persistence)
    }

    /// Await durability of one live agent's Session in the bound storage.
    /// Returns false when the Session has no writer.
    pub(super) async fn flush(&self, agent: &Agent) -> Result<bool, String> {
        self.persistence()
            .flush_session(&agent.session())
            .await
            .map_err(|error| error.to_string())
    }

    fn install_composer(&self, child: &Arc<Agent>) -> Arc<AgentTurnComposer> {
        self.host
            .get()
            .and_then(|host| (host.composer)(child.clone()))
            .unwrap_or_else(|| {
                AgentTurnComposer::install(child.clone(), self.turn_composition.clone())
            })
    }

    /// The name other tree members use for `agent`.
    fn address_of(&self, agent: &Arc<Agent>) -> String {
        agent_address(self.path_of(agent).as_deref(), agent.id().as_str())
    }

    /// Change the limits that later delegations are checked against.
    pub fn set_limits(&self, max_depth: usize, max_active: usize) {
        self.max_depth.store(max_depth, Ordering::Relaxed);
        self.max_active.store(max_active, Ordering::Relaxed);
    }

    /// Record whether the approval capability is composed, so delegated
    /// children are seeded with the `never` approval policy.
    pub fn set_approval_pinned(&self, composed: bool) {
        self.approval_pinned.store(composed, Ordering::SeqCst);
    }

    /// Capture the delegation policy the parent's log carries: its explicit
    /// sandbox mode, an Auto or Full access permission preset, and the
    /// approval pin. Deployment defaults are never captured.
    fn delegated_policies(&self, parent_events: &[dsh_core::events::EventEnvelope]) -> DelegatedPolicyOverrides {
        let last = |kind: &str, field: &str| {
            parent_events
                .iter()
                .rev()
                .find(|event| event.kind == kind)
                .and_then(|event| event.data.get(field).and_then(Value::as_str))
                .map(str::to_owned)
        };
        DelegatedPolicyOverrides {
            permission_preset: last("permission/preset", "preset")
                .filter(|preset| preset == "auto" || preset == "danger-full-access"),
            sandbox_mode: last("sandbox/mode", "mode").filter(|mode| {
                matches!(mode.as_str(), "read-only" | "workspace-write" | "danger-full-access")
            }),
            approval_policy: self
                .approval_pinned
                .load(Ordering::SeqCst)
                .then(|| "never".to_owned()),
        }
    }

    /// Subscribe to tree-membership mutations (child admission, settlement,
    /// disposal). Observers re-read [`Self::children_snapshot`] rather than
    /// receiving incremental diffs, mirroring the oracle's derivation of all
    /// views from one authoritative registry.
    pub fn observe_mutations(&self, observer: impl Fn() + Send + Sync + 'static) {
        self.observers
            .lock()
            .expect("subagent observers poisoned")
            .push(Box::new(observer));
    }

    fn publish_mutation(&self) {
        let guard = self.observers.lock().expect("subagent observers poisoned");
        for observer in guard.iter() {
            observer();
        }
    }

    /// Current tree membership as mirrorable facts. `ancestors` is the chain
    /// of creator session ids from the direct parent up to (excluding) the
    /// root, matching the oracle resident Activation shape.
    pub fn children_snapshot(&self) -> Vec<SubagentChildLink> {
        let children = self.children.lock().expect("subagent children poisoned");
        children
            .values()
            .map(|record| {
                let mut ancestors = Vec::new();
                let mut current = record.parent.id().to_string();
                let mut seen = HashSet::new();
                while seen.insert(current.clone()) && current != record.root_id.to_string() {
                    ancestors.push(current.clone());
                    let Some(parent_record) = children.get(&current) else {
                        break;
                    };
                    current = parent_record.parent.id().to_string();
                }
                SubagentChildLink {
                    child_id: record.agent.id().to_string(),
                    parent_id: record.parent.id().to_string(),
                    root_id: record.root_id.to_string(),
                    ancestors,
                    name: record.name.clone(),
                    path: record.path.clone(),
                }
            })
            .collect()
    }

    /// Serializable facts for the worker mirror: children, provider descriptors,
    /// and the tree capacity limit.
    pub fn mirror_snapshot(&self) -> Value {
        let children = self
            .children_snapshot()
            .into_iter()
            .map(|link| {
                json!({
                    "childId": link.child_id,
                    "parentId": link.parent_id,
                    "rootId": link.root_id,
                    "ancestors": link.ancestors,
                    "name": link.name,
                    "path": link.path,
                })
            })
            .collect::<Vec<_>>();
        let providers = self
            .providers
            .lock()
            .expect("subagent providers poisoned")
            .values()
            .map(|provider| {
                json!({
                    "name": provider.name,
                    "inheritsParentContext": provider.inherits_parent_context,
                    "continuable": true,
                    "capabilities": {
                        "agentOptions": provider.capabilities.agent_options,
                        "agentPreset": provider.capabilities.agent_preset,
                        "outputSchema": provider.capabilities.output_schema,
                        "depthLimit": provider.capabilities.depth_limit,
                    },
                })
            })
            .collect::<Vec<_>>();
        json!({
            "children": children,
            "providers": providers,
            "maxActive": self.max_active.load(Ordering::Relaxed),
            "maxDepth": self.max_depth.load(Ordering::Relaxed),
        })
    }

    /// Resolve an exact live agent by session id, enforcing the oracle's
    /// authority rule across the bridge: a serialized reference only carries
    /// authority while the canonical registry holds the live agent.
    pub fn exact_live_by_id(&self, id: &str) -> Result<Arc<Agent>, String> {
        self.agents
            .get(&SessionId::from(id.to_owned()))
            .ok_or_else(|| "subagent tree access requires the exact live caller".to_owned())
    }

    /// Oracle `sendMessage` semantics: steer one model-authored message to
    /// another member of the same subagent tree. A running target receives it
    /// at its next step; an idle target starts a turn.
    pub fn send_message(
        self: &Arc<Self>,
        sender: Arc<Agent>,
        target_id: &str,
        content: Value,
    ) -> Result<String, String> {
        if !self.exact_live(&sender) {
            return Err("subagent tree access requires the exact live caller".into());
        }
        let target = self.exact_live_by_id(target_id)?;
        let sender_root = self.root_of(sender.clone())?;
        let target_root = self.root_of(target.clone())?;
        if sender_root.id() != target_root.id() {
            return Err("subagent message target is outside the sender's tree".into());
        }
        if sender.id() == target.id() {
            return Err("send_message requires another agent in the subagent tree".into());
        }
        let message = create_agent_message(
            sender.id(),
            &self.address_of(&sender),
            content_blocks(content)?,
        );
        let message_id = message.id.clone();
        let message = durable_message(&message)?;
        self.deliver(&target, message, true)?;
        if let Some(record) = self
            .record_of(&sender)
            .filter(|record| record.parent.id() == target.id())
        {
            *record
                .messaged_parent_at
                .lock()
                .expect("subagent message mark poisoned") = Some(sender.session().len());
        }
        Ok(message_id)
    }

    /// Hand one message to a live member. With `steer`, a running target reads
    /// it at its next step instead of after its turn. A finished child that
    /// gets more work reports again when it is done.
    fn deliver(
        self: &Arc<Self>,
        target: &Arc<Agent>,
        message: UserMessage,
        steer: bool,
    ) -> Result<(), String> {
        let restarted = self
            .record_of(target)
            .filter(|record| record.settled.swap(false, Ordering::SeqCst));
        if let Some(record) = &restarted {
            record
                .output_start
                .store(target.session().len(), Ordering::SeqCst);
        }
        let accepted = if steer && target.status() == AgentRuntimeStatus::Running {
            target.steer(message)
        } else {
            target.followup(message)
        };
        if let Some(record) = restarted {
            if accepted.is_ok() {
                self.spawn_settlement_observer(record);
            } else {
                record.settled.store(true, Ordering::SeqCst);
            }
        }
        accepted.map(|_| ()).map_err(|error| error.to_string())
    }

    /// Oracle `deliverPrompt`: hand a person's message to a continuable child,
    /// bringing back one that is no longer live while its parent still is.
    pub async fn prompt_child(
        self: &Arc<Self>,
        child_id: &str,
        content: Value,
        source: Value,
        steer: bool,
    ) -> Result<String, SubagentPromptError> {
        let child = self
            .live_child(&SessionId::from(child_id.to_owned()))
            .await?;
        let message_id = dsh_prelude::uuid::Uuid::new_v4().to_string();
        let message = UserMessage::from_value(json!({
            "id": message_id,
            "role": "user",
            "content": content,
            "source": source,
        }))
        .map_err(|error| SubagentPromptError::Unavailable(error.to_string()))?;
        self.deliver(&child, message, steer)
            .map_err(SubagentPromptError::Unavailable)?;
        Ok(message_id)
    }

    /// The live child, reactivated from its stored log when necessary.
    async fn live_child(
        self: &Arc<Self>,
        child_id: &SessionId,
    ) -> Result<Arc<Agent>, SubagentPromptError> {
        // Ancestors between the child and its live root, nearest last.
        let mut cold = Vec::new();
        let mut next = child_id.clone();
        let mut live = loop {
            if let Some(agent) = self.agents.get(&next) {
                break agent;
            }
            let inspection = self
                .persistence()
                .inspect_session(&next)
                .await
                .map_err(|error| SubagentPromptError::Unavailable(error.to_string()))?;
            let parent = inspection
                .meta
                .parent_session
                .clone()
                .filter(|_| inspection.meta.origin.is_some());
            let Some(parent) = parent else {
                return Err(if cold.is_empty() {
                    SubagentPromptError::NotResumable
                } else {
                    SubagentPromptError::Unauthorized
                });
            };
            cold.push(next);
            next = parent;
        };
        if cold.is_empty() && live.header().origin.is_none() {
            return Err(SubagentPromptError::Unauthorized);
        }
        while let Some(id) = cold.pop() {
            live = self.resume_child(live, &id).await?;
        }
        Ok(live)
    }

    /// Reactivate one stored child under its live parent.
    async fn resume_child(
        self: &Arc<Self>,
        parent: Arc<Agent>,
        child_id: &SessionId,
    ) -> Result<Arc<Agent>, SubagentPromptError> {
        let _start_permit = self.start_lock.lock().await;
        if let Some(agent) = self.agents.get(child_id) {
            return Ok(agent);
        }
        let unavailable = |error: String| SubagentPromptError::Unavailable(error);
        let root_id = self.root_id_for(&parent);
        if self.active_in_tree(&root_id) >= self.max_active.load(Ordering::Relaxed) {
            return Err(unavailable("subagent limit reached".to_owned()));
        }
        let inspection = self
            .persistence()
            .inspect_session(child_id)
            .await
            .map_err(|error| unavailable(error.to_string()))?;
        // A fork seed can replay an ancestor's descriptor.
        let own = inspection
            .events
            .get(inspection.inherited_event_count.get() as usize..)
            .unwrap_or_default();
        let descriptor = match fold_subagent_descriptor(own) {
            // This service does not rebuild a persona or a tool restriction.
            Ok(Some(SubagentDescriptorData::Continuable(data)))
                if data.persona.is_none() && data.tool_filter.is_none() =>
            {
                data
            }
            _ => return Err(SubagentPromptError::NotResumable),
        };
        let name = catalog_from_events(parent.inherited_event_count(), &parent.events())
            .map_err(|error| unavailable(error.message))?
            .iter()
            .find(|entry| entry.id() == child_id)
            .ok_or(SubagentPromptError::Unauthorized)?
            .name()
            .map(str::to_owned);
        let scope_key = ScopeKey::new();
        let preset_scope = match self.turn_composition.preset_registry() {
            Some(presets) => Some(
                bind_child_preset_scope(
                    presets,
                    inspection.meta.agent_preset.as_deref(),
                    parent.scope_key().id(),
                    scope_key,
                    Some(&self.turn_composition.tool_registry.scope_graph()),
                )
                .await
                .map_err(unavailable)?
                .1,
            ),
            None => None,
        };
        let options = AgentOptions {
            provider: descriptor.agent_provider,
            model: descriptor.agent_model,
            reasoning_effort: descriptor.agent_reasoning_effort,
            max_tokens: parent.options().max_tokens,
        };
        let session = self
            .persistence()
            .resume_session(child_id)
            .await
            .map_err(|error| unavailable(error.to_string()))?;
        let child = self
            .agents
            .activate_with_scope(session, options, scope_key)
            .map_err(|error| unavailable(error.to_string()))?;
        let composer = self.install_composer(&child);
        let path = join_agent_path(self.path_of(&parent).as_deref(), name.as_deref());
        let record = Arc::new(ChildRecord {
            agent: child.clone(),
            parent,
            root_id,
            label: descriptor.label,
            name: name.unwrap_or_else(|| child_id.to_string()),
            path,
            settled: AtomicBool::new(true),
            output_start: AtomicUsize::new(child.session().len()),
            messaged_parent_at: Mutex::new(None),
            _composer: composer,
            _preset_scope: preset_scope,
        });
        self.children
            .lock()
            .expect("subagent children poisoned")
            .insert(child_id.to_string(), record);
        self.publish_mutation();
        Ok(child)
    }

    /// Oracle `interrupt` semantics: cancel the target's current execution
    /// while preserving unclaimed inbox work and the activation itself.
    pub fn interrupt(&self, target_id: &str) -> Result<(), String> {
        let target = self.exact_live_by_id(target_id)?;
        target
            .cancel(dsh_core_agent::CancelCause::User, true)
            .map_err(|error| error.to_string())
    }

    /// Stop one child's turn for a person. A child that is not live is left alone.
    pub fn interrupt_child(&self, child_id: &str) -> Result<(), String> {
        match self.agents.get(&SessionId::from(child_id.to_owned())) {
            Some(child) if child.header().origin.is_some() => self.interrupt(child_id),
            _ => Ok(()),
        }
    }

    /// Dispose one exact child activation and forget its tree membership.
    pub fn dispose_member(&self, child_id: &str) -> Result<(), String> {
        let record = self
            .children
            .lock()
            .expect("subagent children poisoned")
            .remove(child_id);
        if let Some(record) = record {
            self.agents.dispose(&record.agent.id());
            self.publish_mutation();
        }
        Ok(())
    }

    /// Targeted recursive drain of selected creation branches under one parent.
    pub async fn drain_children(&self, parent: Arc<Agent>, ids: &[String]) -> Result<(), String> {
        if !self.exact_live(&parent) {
            return Err("subagent tree access requires the exact live caller".into());
        }
        let selected: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let targets = self
            .children
            .lock()
            .expect("subagent children poisoned")
            .iter()
            .filter(|(child_id, record)| {
                selected.contains(child_id.as_str())
                    && self.child_in_branch(record, &parent.id().to_string())
            })
            .map(|(child_id, _)| child_id.clone())
            .collect::<Vec<_>>();
        for child_id in targets {
            self.dispose_member(&child_id)?;
        }
        Ok(())
    }

    fn child_in_branch(&self, record: &Arc<ChildRecord>, ancestor_id: &str) -> bool {
        if record.parent.id().to_string() == ancestor_id {
            return true;
        }
        let children = self.children.lock().expect("subagent children poisoned");
        let mut current = record.parent.id().to_string();
        let mut seen = HashSet::new();
        while seen.insert(current.clone()) {
            let Some(parent_record) = children.get(&current) else {
                return false;
            };
            let next = parent_record.parent.id().to_string();
            if next == ancestor_id {
                return true;
            }
            current = next;
        }
        false
    }

    /// Await one child's settlement and return its closing output facts,
    /// mirroring the oracle activation `result` promise.
    pub async fn activation_result(&self, child_id: &str) -> Result<Value, String> {
        let record = self
            .children
            .lock()
            .expect("subagent children poisoned")
            .get(child_id)
            .cloned()
            .ok_or_else(|| format!("subagent activation \"{child_id}\" is not resident"))?;
        loop {
            record.agent.when_idle().await;
            if record.agent.inbox_state().has_pending() {
                dsh_prelude::tokio::task::yield_now().await;
                continue;
            }
            break;
        }
        let result = record.result();
        Ok(json!({
            "childId": child_id,
            "stopReason": result.stop_reason.as_str(),
            "output": result.output,
        }))
    }

    fn exact_live(&self, agent: &Arc<Agent>) -> bool {
        self.agents
            .get(&agent.id())
            .is_some_and(|current| Arc::ptr_eq(&current, agent))
    }

    pub fn root_of(&self, agent: Arc<Agent>) -> Result<Arc<Agent>, String> {
        if !self.exact_live(&agent) {
            return Err("subagent tree access requires the exact live caller".into());
        }
        let children = self.children.lock().expect("subagent children poisoned");
        let mut current = agent;
        let mut seen = HashSet::new();
        while seen.insert(current.id().to_string()) {
            let Some(record) = children.get(&current.id().to_string()) else {
                return Ok(current);
            };
            current = record.parent.clone();
        }
        Err("subagent parent cycle detected".into())
    }

    pub fn register_provider(&self, provider: SubagentProviderDescriptor) -> Result<(), String> {
        let mut providers = self.providers.lock().expect("subagent providers poisoned");
        if providers.contains_key(&provider.name) {
            return Err(format!(
                "a subagent provider named \"{}\" is already registered",
                provider.name
            ));
        }
        providers.insert(provider.name.clone(), provider);
        Ok(())
    }

    pub fn unregister_provider(&self, name: &str) {
        self.providers
            .lock()
            .expect("subagent providers poisoned")
            .remove(name);
    }

    pub fn provider_names(&self) -> Vec<String> {
        self.providers
            .lock()
            .expect("subagent providers poisoned")
            .keys()
            .cloned()
            .collect()
    }

    fn record_of(&self, member: &Arc<Agent>) -> Option<Arc<ChildRecord>> {
        self.children
            .lock()
            .expect("subagent children poisoned")
            .get(&member.id().to_string())
            .cloned()
    }

    /// Path of an exact live tree member: `""` for a root, `None` below an unnamed creator.
    fn path_of(&self, member: &Arc<Agent>) -> Option<String> {
        match self
            .children
            .lock()
            .expect("subagent children poisoned")
            .get(&member.id().to_string())
        {
            Some(record) => record.path.clone(),
            None => Some(String::new()),
        }
    }

    /// Read one parent's direct-child catalog, preferring the live Session.
    async fn read_catalog(&self, id: &SessionId) -> Result<Vec<SubagentCatalogEntry>, CatalogReadError> {
        if let Some(agent) = self.agents.get(id) {
            return catalog_from_events(agent.inherited_event_count(), &agent.events());
        }
        if let Some(session) = self.persistence().materialized_session(id) {
            return catalog_from_events(session.inherited_event_count(), &session.events());
        }
        let inspection = self
            .persistence()
            .inspect_session(id)
            .await
            .map_err(|error| CatalogReadError {
                message: error.to_string(),
                code: None,
            })?;
        catalog_from_events(inspection.inherited_event_count, &inspection.events)
    }

    /// Oracle `listDescendants`: catalog rows below `root_id` in pre-order.
    pub async fn list_descendants(&self, root_id: &str) -> Result<Value, String> {
        let rows = list_descendants_with(
            SessionId::from(root_id.to_owned()),
            None,
            |id| async move { self.read_catalog(&id).await },
            |id| self.agents.get(id).is_some(),
        )
        .await
        .map_err(|error| match error {
            ListDescendantsError::Subagent(error) => error.message,
            ListDescendantsError::Root(error) => error.message,
        })?;
        dsh_prelude::serde_json::to_value(rows).map_err(|error| error.to_string())
    }

    /// Oracle `resolveName`: `lead`, a slash path through catalogs, or a bare id.
    pub async fn resolve_name(&self, caller: Arc<Agent>, name: &str) -> Result<String, String> {
        let root = self.root_of(caller)?;
        if name == "lead" {
            return Ok(root.id().to_string());
        }
        let resolved = resolve_agent_path_with(root.id(), name, |id| async move {
            self.read_catalog(&id).await
        })
        .await
        .map_err(|error| error.message)?;
        match resolved {
            Some(id) => Ok(id.to_string()),
            None if name.contains('/') => Err(format!(
                "agent name {} was not found in this subagent tree; use list_agents to see the names",
                dsh_prelude::serde_json::to_string(name).unwrap_or_default()
            )),
            None => Ok(name.to_owned()),
        }
    }

    fn root_id_for(&self, parent: &Arc<Agent>) -> SessionId {
        self.children
            .lock()
            .expect("subagent children poisoned")
            .get(&parent.id().to_string())
            .map(|record| record.root_id.clone())
            .unwrap_or_else(|| parent.id())
    }

    fn active_in_tree(&self, root: &SessionId) -> usize {
        self.children
            .lock()
            .expect("subagent children poisoned")
            .values()
            .filter(|record| {
                record.root_id == *root
                    && (!record.settled.load(Ordering::SeqCst)
                        || record.agent.inbox_state().has_pending()
                        || record.agent.status() == AgentRuntimeStatus::Running)
            })
            .count()
    }

    /// Start one continuable in-process child and return the oracle-shaped
    /// activation receipt after the first prompt has been durably admitted.
    pub async fn start_activation(
        self: &Arc<Self>,
        parent: Arc<Agent>,
        request: Value,
    ) -> Result<Value, String> {
        if !self.exact_live(&parent) {
            return Err("subagent creation requires the exact live parent agent".into());
        }
        let _start_permit = self.start_lock.lock().await;
        let provider_name = request
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("spawn")
            .to_owned();
        let provider = self
            .providers
            .lock()
            .expect("subagent providers poisoned")
            .get(&provider_name)
            .cloned()
            .ok_or_else(|| format!("subagent provider \"{provider_name}\" is not registered"))?;
        if request.get("agentPreset").is_some()
            && (!provider.capabilities.agent_preset || provider.inherits_parent_context)
        {
            return Err(format!(
                "subagent provider \"{provider_name}\" does not support independent agent preset selection"
            ));
        }
        if request.get("agentOptions").is_some() && !provider.capabilities.agent_options {
            return Err(format!(
                "subagent provider \"{provider_name}\" does not support the \"agentOptions\" capability"
            ));
        }
        if request.get("outputSchema").is_some() && !provider.capabilities.output_schema {
            return Err(format!(
                "subagent provider \"{provider_name}\" does not support the \"outputSchema\" capability"
            ));
        }
        if request.get("maxDepth").is_some() && !provider.capabilities.depth_limit {
            return Err(format!(
                "subagent provider \"{provider_name}\" does not support the \"depthLimit\" capability"
            ));
        }
        let depth = parent.header().delegation_depth.unwrap_or(0) as usize + 1;
        let max_depth = request
            .get("maxDepth")
            .and_then(Value::as_u64)
            .map(|value| value as usize)
            .unwrap_or_else(|| self.max_depth.load(Ordering::Relaxed));
        if provider.capabilities.depth_limit && depth > max_depth {
            return Err(format!(
                "subagent maximum depth {max_depth} reached; complete this work with the current agents"
            ));
        }
        let root_id = self.root_id_for(&parent);
        let max_active = self.max_active.load(Ordering::Relaxed);
        if self.active_in_tree(&root_id) >= max_active {
            return Err(format!(
                "subagent limit reached (active child limit: {}); wait for an existing child to finish or complete this work with the current agents",
                max_active
            ));
        }
        let child_id = request
            .get("childId")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| dsh_prelude::uuid::Uuid::new_v4().to_string());
        let child_session_id = SessionId::from(child_id.clone());
        if self.agents.get(&child_session_id).is_some()
            || self
                .children
                .lock()
                .expect("subagent children poisoned")
                .contains_key(&child_id)
        {
            return Err(format!("subagent session \"{child_id}\" is already live"));
        }
        let label = request
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("subagent")
            .to_owned();
        let committed_names = catalog_names(
            &catalog_from_events(
                parent.inherited_event_count(),
                &parent.events(),
            )
            .map_err(|error| error.message)?,
        );
        let reservation = self
            .names
            .reserve(
                parent.id().to_string(),
                &committed_names,
                request.get("name").and_then(Value::as_str),
            )
            .map_err(|error| error.message)?;
        let name = reservation.name().to_owned();
        let path = join_agent_path(self.path_of(&parent).as_deref(), Some(&name));
        let prompt = request
            .get("prompt")
            .cloned()
            .ok_or_else(|| "subagent activation requires prompt".to_owned())?;
        let parent_cwd = parent.header().cwd;
        let cwd = request
            .get("cwd")
            .and_then(Value::as_str)
            .map(|raw| {
                if std::path::Path::new(raw).is_absolute() {
                    raw.to_owned()
                } else if let Some(parent_cwd) = &parent_cwd {
                    std::path::Path::new(parent_cwd)
                        .join(raw)
                        .display()
                        .to_string()
                } else {
                    raw.to_owned()
                }
            })
            .or(parent_cwd);
        let parent_events = parent.events();
        let requested_preset = request
            .get("agentPreset")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let scope_key = ScopeKey::new();
        let bound = match self.turn_composition.preset_registry() {
            Some(presets) => Some(
                bind_child_preset_scope(
                    presets,
                    requested_preset.as_deref(),
                    parent.scope_key().id(),
                    scope_key,
                    Some(&self.turn_composition.tool_registry.scope_graph()),
                )
                .await?,
            ),
            None => None,
        };
        let (composed_preset, preset_scope) = match bound {
            Some((id, owner)) => (id, Some(owner)),
            None => (None, None),
        };
        let (seed, inherited) = if provider.inherits_parent_context {
            if let Some(boundary) = parent_events
                .iter()
                .rposition(|event| event.kind == "turn/end")
                .map(|index| index as u64)
            {
                let seed = build_fork_seed_events(&parent_events, boundary)
                    .map_err(|error| error.to_string())?;
                let inherited = Some(
                    SessionLogOffset::try_from(boundary + 1).map_err(|error| error.to_string())?,
                );
                (seed, inherited)
            } else {
                (Vec::new(), None)
            }
        } else {
            (Vec::new(), None)
        };
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: child_session_id.clone(),
            created_at: dsh_prelude::chrono::Utc::now().timestamp_millis().max(0) as u64,
            is_seeded: inherited.is_some(),
            cwd,
            parent_session: Some(parent.id()),
            origin: Some(SessionOrigin::Subagent),
            delegation_depth: Some(depth as u64),
            agent_preset: requested_preset.clone().or(composed_preset),
        };
        let session = self
            .persistence()
            .create_session_with_seed(header, seed, inherited, None)
            .await
            .map_err(|error| error.to_string())?;
        let parent_options = parent.options();
        let request_config = parent.request_header_config().unwrap_or_else(|| json!({}));
        let inherited_provider = request_config
            .get("provider")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or(parent_options.provider);
        let inherited_model = request_config
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or(parent_options.model);
        let inherited_effort = request_config
            .get("reasoningEffort")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or(parent_options.reasoning_effort);
        let overrides = request.get("agentOptions").cloned().unwrap_or(json!({}));
        let override_provider = overrides
            .get("provider")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let override_model = overrides
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let override_effort = overrides
            .get("reasoningEffort")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let route_changed =
            (override_provider.is_some() || override_model.is_some()) && override_effort.is_none();
        let options = AgentOptions {
            provider: override_provider.or(inherited_provider),
            model: override_model.or(inherited_model),
            reasoning_effort: if route_changed {
                None
            } else {
                override_effort.or(inherited_effort)
            },
            max_tokens: overrides
                .get("maxTokens")
                .and_then(Value::as_u64)
                .or(parent_options.max_tokens),
        };
        options.validate()?;
        let descriptor = snapshot_subagent_descriptor(ContinuableSubagentDescriptorInput {
            mode: "continuable".to_owned(),
            provider: provider_name.clone(),
            label: label.clone(),
            agent_provider: options.provider.clone(),
            agent_model: options.model.clone(),
            agent_reasoning_effort: options.reasoning_effort.clone(),
            persona: None,
            tool_filter: None,
        })
        .map(SubagentDescriptorData::Continuable)?;
        // Same order as the TypeScript creation window: explicit preset
        // selection, descriptor, then delegated policy, before registration.
        let mut creation_events = Vec::new();
        if let Some(preset) = &requested_preset {
            creation_events.push(("agent-preset/selected", json!({ "agentPreset": preset })));
        }
        creation_events.push(("subagent/descriptor", descriptor_append_payload(&descriptor)));
        creation_events.extend(fresh_child_policy_events(
            &self.delegated_policies(&parent_events),
        ));
        for (kind, data) in creation_events {
            session
                .append(SessionEventInput {
                    kind: kind.to_owned(),
                    data,
                    surface_op: None,
                    source_event_seqs: None,
                    ignorable: None,
                    time: None,
                })
                .map_err(|error| error.to_string())?;
        }
        let child = self
            .agents
            .activate_with_scope(session, options, scope_key)
            .map_err(|error| error.to_string())?;
        let composer = self.install_composer(&child);
        let record = Arc::new(ChildRecord {
            agent: child.clone(),
            parent: parent.clone(),
            root_id,
            label: label.clone(),
            name: name.clone(),
            path: path.clone(),
            settled: AtomicBool::new(false),
            output_start: AtomicUsize::new(child.session().len()),
            messaged_parent_at: Mutex::new(None),
            _composer: composer,
            _preset_scope: preset_scope,
        });
        self.children
            .lock()
            .expect("subagent children poisoned")
            .insert(child_id.clone(), record.clone());
        self.publish_mutation();
        let mut message = create_agent_message(
            parent.id(),
            &self.address_of(&parent),
            content_blocks(prompt)?,
        );
        message.content = with_result_delivery_guidance(message.content);
        let message_id = message.id.clone();
        let message = durable_message(&message)?;
        child.followup(message).map_err(|error| error.to_string())?;
        parent
            .append_event(
                "subagent/catalog",
                establish_catalog_child_data(
                    child_session_id.clone(),
                    child.header().created_at,
                    label.clone(),
                    name.clone(),
                ),
            )
            .map_err(|error| error.to_string())?;
        drop(reservation);
        self.spawn_settlement_observer(record);
        Ok(json!({
            "id": child_id,
            "name": agent_address(path.as_deref(), &child_id),
            "messageId": message_id,
            "provider": provider_name,
            "local": true,
        }))
    }

    fn spawn_settlement_observer(self: &Arc<Self>, record: Arc<ChildRecord>) {
        let service = self.clone();
        dsh_prelude::tokio::spawn(async move {
            loop {
                record.agent.when_idle().await;
                if record.agent.inbox_state().has_pending() {
                    dsh_prelude::tokio::task::yield_now().await;
                    continue;
                }
                if record.settled.swap(true, Ordering::SeqCst) {
                    return;
                }
                if let Err(error) = service
                    .persistence()
                    .flush_session(&record.agent.session())
                    .await
                {
                    eprintln!(
                        "[subagent] best-effort final session flush failed; the persisted state may be unavailable or stale on resume: {error}"
                    );
                }
                service.report_completion(&record);
                return;
            }
        });
    }

    fn report_completion(&self, record: &Arc<ChildRecord>) {
        let notice = create_settlement_message(
            record.agent.id(),
            &agent_address(record.path.as_deref(), record.agent.id().as_str()),
            &record.result(),
            true,
            record.closed_with_message(),
        );
        let delivered = durable_message(&notice).and_then(|message| {
            if record.parent.status() == AgentRuntimeStatus::Idle {
                record.parent.followup(message)
            } else {
                record.parent.steer(message)
            }
            .map_err(|error| error.to_string())
        });
        if let Err(error) = delivered {
            eprintln!(
                "[subagent] \"{}\" settlement notice was not delivered to its parent: {error}",
                record.agent.id()
            );
        }
    }

    pub async fn drain_descendants(&self, root: Arc<Agent>) -> Result<(), String> {
        if !self.exact_live(&root) {
            return Err("subagent tree access requires the exact live caller".into());
        }
        let root_id = self.root_id_for(&root);
        let children = self
            .children
            .lock()
            .expect("subagent children poisoned")
            .values()
            .filter(|record| record.root_id == root_id)
            .map(|record| record.agent.clone())
            .collect::<Vec<_>>();
        for child in children {
            self.agents.dispose(&child.id());
        }
        self.children
            .lock()
            .expect("subagent children poisoned")
            .retain(|_, record| record.root_id != root_id);
        self.publish_mutation();
        Ok(())
    }
}

impl NativeSubagentService {
    /// Join progressing subagent tree work for its root, mirroring the oracle
    /// `waitForTreeWork` semantics over the native activation records.
    pub async fn join_tree_work(&self, agent: &Arc<Agent>) -> Result<bool, String> {
        let root = self.root_of(agent.clone())?;
        if !Arc::ptr_eq(&root, agent) {
            return Ok(false);
        }
        let root_id = root.id();
        let mut observed = false;
        loop {
            let children = self
                .children
                .lock()
                .expect("subagent children poisoned")
                .values()
                .filter(|record| record.root_id == root_id)
                .cloned()
                .collect::<Vec<_>>();
            let child_count = children.len();
            let mut running = false;
            for child in children {
                if child.agent.status() == AgentRuntimeStatus::Running {
                    observed = true;
                    running = true;
                    child.agent.when_idle().await;
                }
            }
            if !running {
                let current_count = self
                    .children
                    .lock()
                    .expect("subagent children poisoned")
                    .values()
                    .filter(|record| record.root_id == root_id)
                    .count();
                if current_count == child_count {
                    return Ok(observed);
                }
            }
            dsh_prelude::tokio::task::yield_now().await;
        }
    }
}

#[async_trait]
impl HeadlessTreeWork for NativeSubagentService {
    async fn wait_for_tree_work(&self, agent: &Arc<Agent>) -> dsh_prelude::anyhow::Result<bool> {
        self.join_tree_work(agent)
            .await
            .map_err(dsh_prelude::anyhow::Error::msg)
    }
}

/// Fold a Session's `subagent/catalog` events into its current direct-child rows.
fn catalog_from_events(
    inherited: SessionLogOffset,
    events: &[dsh_core::events::EventEnvelope],
) -> Result<Vec<SubagentCatalogEntry>, CatalogReadError> {
    let mut state = SubagentCatalogState::new(inherited);
    for event in events {
        state = state.apply(event).map_err(|message| CatalogReadError {
            message,
            code: Some("SESSION_QUERY_CORRUPT_SESSION".to_owned()),
        })?;
    }
    Ok(state.entries())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_api_session_controller::units::u002::composer::TurnCompositionServices;
    use dsh_core_agent_loop::{
        Cancellation, Failure, FinishReason, ModelAdapter, ModelRequest, ModelRoute, ModelStream,
        PreparedModel, StreamChunk,
    };
    use dsh_core_tools::units::u022a::ToolRegistry;
    use dsh_prelude::futures::{StreamExt, stream};
    use dsh_session_session_persistence_jsonl::JsonlCompression;
    use dsh_session_session_persistence_jsonl::units::u020b::JsonlSessionPersistence;

    struct ReplyModel;

    struct ReplyPrepared(ModelRoute);

    #[async_trait]
    impl ModelAdapter for ReplyModel {
        async fn prepare(
            &self,
            route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            Ok(Box::new(ReplyPrepared(route.clone())))
        }
    }

    impl PreparedModel for ReplyPrepared {
        fn route(&self) -> &ModelRoute {
            &self.0
        }

        fn stream(
            self: Box<Self>,
            _request: ModelRequest,
            _signal: Cancellation,
        ) -> Result<ModelStream, Failure> {
            let chunks = vec![
                Ok(StreamChunk::TextDelta {
                    index: 0,
                    text: "done".into(),
                }),
                Ok(StreamChunk::Finish {
                    reason: FinishReason::Stop,
                    replay_state: None,
                }),
            ];
            Ok(stream::iter(chunks).boxed())
        }
    }

    async fn service_with_parent(
        root: &std::path::Path,
    ) -> (Arc<NativeSubagentService>, Arc<Agent>) {
        let backend = JsonlSessionPersistence::open_root(root, JsonlCompression::None).unwrap();
        let runtime = SessionPersistenceRuntime::new(Arc::new(backend));
        let agents = runtime.agents();
        let session = runtime
            .create_session(SessionHeader {
                version: SESSION_FORMAT_VERSION,
                id: SessionId::from("parent".to_owned()),
                created_at: 1,
                is_seeded: false,
                cwd: Some(root.display().to_string()),
                parent_session: None,
                origin: None,
                delegation_depth: None,
                agent_preset: None,
            })
            .await
            .unwrap();
        let options = AgentOptions {
            provider: Some("test".into()),
            model: Some("test".into()),
            ..AgentOptions::default()
        };
        let parent = agents.activate(session, options).unwrap();
        let composition = TurnCompositionServices::new(Arc::new(ReplyModel), Arc::new(ToolRegistry::new()));
        let service = NativeSubagentService::new(agents, runtime, composition, 3, 4);
        service
            .register_provider(SubagentProviderDescriptor::spawn("spawn"))
            .unwrap();
        (service, parent)
    }

    fn append(agent: &Agent, kind: &str, data: Value) {
        agent
            .session()
            .append(SessionEventInput {
                kind: kind.into(),
                data,
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .unwrap();
    }

    #[tokio::test]
    async fn child_log_opens_with_descriptor_and_delegated_policy_like_the_typescript_host() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_parent(root.path()).await;
        service.set_approval_pinned(true);
        append(&parent, "sandbox/mode", json!({ "mode": "workspace-write" }));
        append(&parent, "permission/preset", json!({ "preset": "auto" }));
        append(&parent, "approval/policy", json!({ "policy": "ask" }));
        let receipt = service
            .start_activation(parent.clone(), json!({ "prompt": "a", "label": "Probe" }))
            .await
            .unwrap();
        let child = service
            .agents
            .get(&SessionId::from(receipt["id"].as_str().unwrap().to_owned()))
            .unwrap();
        let events = child.events();
        let opening: Vec<(&str, &Value)> = events
            .iter()
            .take(4)
            .map(|event| (event.kind.as_str(), &event.data))
            .collect();
        assert_eq!(opening[0].0, "subagent/descriptor");
        assert_eq!(opening[0].1["mode"], "continuable");
        assert_eq!(opening[0].1["provider"], "spawn");
        assert_eq!(opening[0].1["label"], "Probe");
        assert_eq!(opening[0].1["agentModel"], "test");
        assert_eq!(
            opening[1],
            ("sandbox/mode", &json!({ "mode": "workspace-write", "source": "delegation" }))
        );
        assert_eq!(
            opening[2],
            ("approval/policy", &json!({ "policy": "never", "source": "delegation" }))
        );
        assert_eq!(opening[3], ("permission/preset", &json!({ "preset": "auto" })));
    }

    #[tokio::test]
    async fn child_policy_capture_ignores_unpinned_approval_and_non_auto_presets() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_parent(root.path()).await;
        append(&parent, "permission/preset", json!({ "preset": "workspace-write" }));
        let captured = service.delegated_policies(&parent.events());
        assert_eq!(captured, DelegatedPolicyOverrides::default());
    }

    #[tokio::test]
    async fn explicit_preset_is_recorded_on_the_child_header_and_log() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_parent(root.path()).await;
        let receipt = service
            .start_activation(
                parent.clone(),
                json!({ "prompt": "a", "label": "Probe", "agentPreset": "reviewer" }),
            )
            .await
            .unwrap();
        let child = service
            .agents
            .get(&SessionId::from(receipt["id"].as_str().unwrap().to_owned()))
            .unwrap();
        assert_eq!(child.header().agent_preset.as_deref(), Some("reviewer"));
        let events = child.events();
        assert_eq!(events[0].kind, "agent-preset/selected");
        assert_eq!(events[0].data, json!({ "agentPreset": "reviewer" }));
        assert_eq!(events[1].kind, "subagent/descriptor");
    }

    struct BrokenModel;

    #[async_trait]
    impl ModelAdapter for BrokenModel {
        async fn prepare(
            &self,
            _route: &ModelRoute,
            _signal: &Cancellation,
        ) -> Result<Box<dyn PreparedModel>, Failure> {
            Err(Failure::new("TEST_NO_MODEL", "no model"))
        }
    }

    async fn settlement_notice(parent: &Arc<Agent>) -> Value {
        for _ in 0..500 {
            let notice = parent.events().into_iter().find_map(|event| {
                event
                    .data
                    .get("inserted")?
                    .as_array()?
                    .iter()
                    .find(|message| message["source"]["kind"] == "subagent-settled")
                    .cloned()
            });
            if let Some(notice) = notice {
                return notice;
            }
            dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("the parent never received a settlement notice");
    }

    #[tokio::test]
    async fn children_run_on_the_bound_host() {
        let root = tempfile::tempdir().unwrap();
        let host_root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_parent(root.path()).await;
        let host = SessionPersistenceRuntime::new(Arc::new(
            JsonlSessionPersistence::open_root(host_root.path(), JsonlCompression::None).unwrap(),
        ));
        let composed = Arc::new(Mutex::new(Vec::new()));
        let seen = composed.clone();
        service
            .bind_host(
                host.clone(),
                Arc::new(move |agent| {
                    seen.lock().unwrap().push(agent.id());
                    Some(AgentTurnComposer::install(
                        agent,
                        TurnCompositionServices::new(
                            Arc::new(ReplyModel),
                            Arc::new(ToolRegistry::new()),
                        ),
                    ))
                }),
            )
            .unwrap();
        let receipt = service
            .start_activation(parent.clone(), json!({ "prompt": "a", "label": "Probe" }))
            .await
            .unwrap();
        let child = SessionId::from(receipt["id"].as_str().unwrap().to_owned());
        assert!(host.materialized_session(&child).is_some());
        assert_eq!(*composed.lock().unwrap(), vec![child]);
        let notice = settlement_notice(&parent).await;
        assert_eq!(notice["source"]["stopReason"], "completed");
        assert_eq!(notice["content"][1]["text"], "Its closing message:");
        assert_eq!(notice["content"][2]["text"], "done");
    }

    #[tokio::test]
    async fn a_failed_child_is_reported_as_failed() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_parent(root.path()).await;
        service
            .bind_host(
                service.persistence.clone(),
                Arc::new(|agent| {
                    Some(AgentTurnComposer::install(
                        agent,
                        TurnCompositionServices::new(
                            Arc::new(BrokenModel),
                            Arc::new(ToolRegistry::new()),
                        ),
                    ))
                }),
            )
            .unwrap();
        service
            .start_activation(parent.clone(), json!({ "prompt": "a", "label": "Probe" }))
            .await
            .unwrap();
        let notice = settlement_notice(&parent).await;
        assert_eq!(notice["source"]["stopReason"], "error");
        assert_eq!(
            notice["content"][0]["text"],
            "Background subagent agent-1 failed before it finished."
        );
    }

    #[tokio::test]
    async fn children_get_sibling_unique_names_catalog_events_and_listings() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_parent(root.path()).await;
        let first = service
            .start_activation(parent.clone(), json!({ "prompt": "a", "label": "A" }))
            .await
            .unwrap();
        assert_eq!(first["name"], "agent-1");
        let second = service
            .start_activation(
                parent.clone(),
                json!({ "prompt": "b", "label": "B", "name": "scout" }),
            )
            .await
            .unwrap();
        assert_eq!(second["name"], "scout");
        let duplicate = service
            .start_activation(
                parent.clone(),
                json!({ "prompt": "c", "label": "C", "name": "scout" }),
            )
            .await
            .unwrap_err();
        assert!(duplicate.contains("already used by another subagent"), "{duplicate}");
        let invalid = service
            .start_activation(
                parent.clone(),
                json!({ "prompt": "d", "label": "D", "name": "Lead" }),
            )
            .await
            .unwrap_err();
        assert!(invalid.contains("is invalid"), "{invalid}");

        let catalog = parent
            .events()
            .into_iter()
            .filter(|event| event.kind == "subagent/catalog")
            .collect::<Vec<_>>();
        assert_eq!(catalog.len(), 2);
        assert_eq!(catalog[0].data["name"], "agent-1");
        assert_eq!(catalog[1].data["mode"], "continuable");

        let rows = service.list_descendants("parent").await.unwrap();
        let rows = rows.as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["kind"], "child");
        assert_eq!(rows[0]["id"], first["id"]);
        assert_eq!(rows[0]["parentId"], "parent");
        assert_eq!(rows[0]["depth"], 1);
        assert_eq!(rows[1]["path"], "scout");

        assert_eq!(
            service.resolve_name(parent.clone(), "scout").await.unwrap(),
            second["id"].as_str().unwrap()
        );
        assert_eq!(service.resolve_name(parent.clone(), "lead").await.unwrap(), "parent");
        let missing = service.resolve_name(parent, "no/such").await.unwrap_err();
        assert!(missing.contains("was not found in this subagent tree"), "{missing}");
    }

    #[tokio::test]
    async fn a_person_can_message_a_child_that_is_no_longer_live() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_parent(root.path()).await;
        let receipt = service
            .start_activation(parent.clone(), json!({ "prompt": "a", "label": "Probe" }))
            .await
            .unwrap();
        let id = receipt["id"].as_str().unwrap().to_owned();
        let child_id = SessionId::from(id.clone());
        settlement_notice(&parent).await;
        service.dispose_member(&id).unwrap();
        for _ in 0..200 {
            if service.persistence.materialized_session(&child_id).is_none() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert!(service.agents.get(&child_id).is_none());

        let source = json!({ "kind": "user", "rpcId": "r1" });
        let content = json!([{ "type": "text", "text": "more" }]);
        let message = service
            .prompt_child(&id, content.clone(), source.clone(), false)
            .await
            .unwrap();
        let child = service.agents.get(&child_id).expect("child is live again");
        let answered = || {
            let events = child.events();
            let read = events.iter().position(|event| {
                event.kind == "user/message"
                    && event.data.get("id").and_then(Value::as_str) == Some(message.as_str())
            });
            read.is_some_and(|at| events[at..].iter().any(|event| event.kind == "turn/end"))
        };
        for _ in 0..400 {
            if answered() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert!(answered());
        assert_eq!(
            service
                .prompt_child("parent", content, source, false)
                .await
                .unwrap_err(),
            SubagentPromptError::Unauthorized
        );
    }
}
