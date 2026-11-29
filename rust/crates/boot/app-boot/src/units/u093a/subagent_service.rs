//! Production subagent service composition over the canonical live Agent plane.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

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
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};
use dsh_session_session_persistence::SessionPersistenceRuntime;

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
    settled: AtomicBool,
    completion_reported: AtomicBool,
    _composer: Arc<AgentTurnComposer>,
}

/// Native activation-owned subagent service. Tree membership is keyed by the
/// exact live `Arc<Agent>` allocations in the canonical registry; callers
/// cannot forge ownership with only a session id.
pub struct NativeSubagentService {
    agents: LiveAgentRegistry,
    persistence: SessionPersistenceRuntime,
    turn_composition: TurnCompositionServices,
    max_depth: usize,
    max_active: usize,
    providers: Mutex<HashMap<String, SubagentProviderDescriptor>>,
    children: Mutex<HashMap<String, Arc<ChildRecord>>>,
    start_lock: dsh_prelude::tokio::sync::Mutex<()>,
    observers: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
}

/// Serializable tree-membership facts for one live child, mirrored across the
/// JS bridge so worker projections can answer oracle-synchronous tree reads.
#[derive(Clone, Debug)]
pub struct SubagentChildLink {
    pub child_id: String,
    pub parent_id: String,
    pub root_id: String,
    pub ancestors: Vec<String>,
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
            max_depth,
            max_active,
            providers: Mutex::new(HashMap::new()),
            children: Mutex::new(HashMap::new()),
            start_lock: dsh_prelude::tokio::sync::Mutex::new(()),
            observers: Mutex::new(Vec::new()),
        })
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
                    "supportsFollowup": true,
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
            "maxActive": self.max_active,
            "maxDepth": self.max_depth,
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
        &self,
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
        let blocks = match content {
            Value::String(text) => json!([{ "type": "text", "text": text }]),
            Value::Array(_) => content,
            other => json!([{ "type": "text", "text": other.to_string() }]),
        };
        let message_id = dsh_prelude::uuid::Uuid::new_v4().to_string();
        let message = UserMessage::from_value(json!({
            "id": message_id,
            "role": "user",
            "content": blocks,
            "source": {
                "kind": "agent-message",
                "form": "relay",
                "senderSessionId": sender.id().to_string(),
            }
        }))
        .map_err(|error| error.to_string())?;
        if target.status() == AgentRuntimeStatus::Running {
            target.steer(message).map_err(|error| error.to_string())?;
        } else {
            target
                .followup(message)
                .map_err(|error| error.to_string())?;
        }
        Ok(message_id)
    }

    /// Oracle `interrupt` semantics: cancel the target's current execution
    /// while preserving unclaimed inbox work and the activation itself.
    pub fn interrupt(&self, target_id: &str) -> Result<(), String> {
        let target = self.exact_live_by_id(target_id)?;
        target
            .cancel(dsh_core_agent::CancelCause::User, true)
            .map_err(|error| error.to_string())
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
        let output = record
            .agent
            .events()
            .iter()
            .rev()
            .find_map(|event| {
                if event.kind != "assistant/message" {
                    return None;
                }
                event.data.pointer("/message/content").cloned()
            })
            .unwrap_or_else(|| json!([{ "type": "text", "text": "" }]));
        Ok(json!({
            "childId": child_id,
            "stopReason": "completed",
            "output": output,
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
            .unwrap_or(self.max_depth);
        if provider.capabilities.depth_limit && depth > max_depth {
            return Err(format!(
                "subagent maximum depth {max_depth} reached; complete this work with the current agents"
            ));
        }
        let root_id = self.root_id_for(&parent);
        if self.active_in_tree(&root_id) >= self.max_active {
            return Err(format!(
                "subagent limit reached (active child limit: {}); wait for an existing child to finish or complete this work with the current agents",
                self.max_active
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
            agent_preset: request
                .get("agentPreset")
                .and_then(Value::as_str)
                .map(str::to_owned),
        };
        let session = self
            .persistence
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
        let child = self
            .agents
            .activate(session, options)
            .map_err(|error| error.to_string())?;
        let composer = AgentTurnComposer::install(child.clone(), self.turn_composition.clone());
        let record = Arc::new(ChildRecord {
            agent: child.clone(),
            parent: parent.clone(),
            root_id,
            label: label.clone(),
            settled: AtomicBool::new(false),
            completion_reported: AtomicBool::new(false),
            _composer: composer,
        });
        self.children
            .lock()
            .expect("subagent children poisoned")
            .insert(child_id.clone(), record.clone());
        self.publish_mutation();
        let mut content = match prompt {
            Value::String(text) => json!([{ "type": "text", "text": text }]),
            Value::Array(_) => prompt,
            other => json!([{ "type": "text", "text": other.to_string() }]),
        };
        let sender_name = if self
            .children
            .lock()
            .expect("subagent children poisoned")
            .contains_key(&parent.id().to_string())
        {
            parent.id().to_string()
        } else {
            "lead".to_owned()
        };
        if let Some(blocks) = content.as_array_mut() {
            blocks.insert(
                0,
                json!({ "type": "text", "text": format!("Agent {sender_name} sent a message: ") }),
            );
            blocks.push(json!({
                "type": "text",
                "text": "Your final answer is delivered automatically if your parent is still online. Include the result and relevant evidence in that answer; the parent does not receive your full transcript, tool output, or reasoning. If your last action is a message to your parent, the completion notice omits your final answer; include the result and relevant evidence in that message."
            }));
        }
        let message_id = dsh_prelude::uuid::Uuid::new_v4().to_string();
        let message = UserMessage::from_value(json!({
            "id": message_id,
            "role": "user",
            "content": content,
            "source": {
                "kind": "agent-message",
                "form": "relay",
                "senderSessionId": parent.id().to_string(),
            }
        }))
        .map_err(|error| error.to_string())?;
        child.followup(message).map_err(|error| error.to_string())?;
        self.spawn_settlement_observer(record);
        Ok(json!({
            "id": child_id,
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
                if !record.completion_reported.swap(true, Ordering::SeqCst) {
                    service.report_completion(&record);
                }
                return;
            }
        });
    }

    fn report_completion(&self, record: &Arc<ChildRecord>) {
        let output = record
            .agent
            .events()
            .iter()
            .rev()
            .find_map(|event| {
                if event.kind != "assistant/message" {
                    return None;
                }
                event.data.pointer("/message/content").cloned()
            })
            .unwrap_or_else(|| json!([{ "type": "text", "text": "" }]));
        let text = output
            .as_array()
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|block| block.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("")
            })
            .unwrap_or_default();
        let summary = format!(
            "Background subagent {} finished and will do no further work unless you send it more.",
            record.label
        );
        let mut content = vec![json!({ "type": "text", "text": summary.clone() })];
        if text.is_empty() {
            content.push(json!({ "type": "text", "text": "It left no closing message." }));
        } else {
            content.push(json!({ "type": "text", "text": "Its closing message:" }));
            content.push(json!({ "type": "text", "text": text }));
        }
        let message = UserMessage::from_value(json!({
            "id": dsh_prelude::uuid::Uuid::new_v4().to_string(),
            "role": "user",
            "content": content,
            "source": {
                "kind": "subagent-settled",
                "form": "notice",
                "summary": summary,
                "stopReason": "completed",
                "senderSessionId": record.agent.id().to_string(),
            }
        }));
        if let Ok(message) = message {
            let _ = record.parent.followup(message);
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
