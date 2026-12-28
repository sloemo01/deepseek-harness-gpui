//! Production subagent service composition over the canonical live Agent plane.

#[cfg(test)]
mod fork_tests;
mod places;
#[cfg(test)]
mod residency_tests;
mod structured;
mod worker_providers;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use dsh_api_session_controller::units::u002::composer::{
    AgentTurnComposer, OpenAiCompletionsModelAdapter, TurnCompositionServices, llm_runtime_model,
};
use dsh_llm_llm::units::u085c::runtime::{LLM_RUNTIME_SERVICE_KEY, LlmRuntime};
use dsh_bundle_headless::units::u103a::runner::HeadlessTreeWork;
use dsh_core::events::EventEnvelope;
use dsh_core::ids::{SessionId, SessionLogOffset};
use dsh_core::session_header::SessionOrigin;
use dsh_core_agent::units::u031b::{AgentOptions, AgentRuntimeStatus, ModelSelection};
use dsh_core_agent::{Agent, LiveAgentRegistry, UserMessage};
use dsh_core_session::units::u023a::build_fork_seed_events;
use dsh_core_session::{SESSION_FORMAT_VERSION, SessionHeader};
use dsh_llm_llm::units::u085a::types::ContentBlock;
use dsh_prelude::async_trait;
use dsh_prelude::futures::FutureExt;
use dsh_prelude::serde_json::{Value, json};
use dsh_session_session_persistence::SessionPersistenceRuntime;
use dsh_session_session_projection::integration::SessionProjectionRuntime;
use dsh_api_session_controller::units::u002::presets::{BoundPresetScope, bind_child_preset_scope};
use dsh_core_scope::units::u041a::ScopeKey;
use dsh_core_tools::units::u022a::assert_object_json_schema;
use dsh_core_session::units::u023a::SessionEventInput;
use super::outside_subagents::{OutsideChild, OutsideSubagents, OutsideTask};
use dsh_prelude::tokio::sync::watch;
use tokio_util::sync::CancellationToken;
use dsh_subagent_subagent::units::u021a::{
    SiblingNameReservation, SubagentStopReason, establish_external_catalog_child_data,
    ContinuableSubagentDescriptorInput, DelegatedPolicyOverrides, SubagentDescriptorData,
    descriptor_append_payload, fold_subagent_descriptor, fresh_child_policy_events, snapshot_subagent_descriptor,
    CatalogReadError, ListDescendantsError, SiblingNameReservations, SubagentCatalogEntry,
    SubagentCatalogState, agent_address, catalog_names, establish_catalog_child_data,
    OneShotSubagentDescriptorData, SUBAGENT_DESCRIPTOR_VERSION, establish_one_shot_catalog_child_data,
    SubagentResult, create_agent_message, create_settlement_message, epoch_stop_reason,
    final_assistant_output, fold_consumed_work, join_agent_path, list_descendants_with, resolve_agent_path_with,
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
    provider: String,
    label: String,
    /// Sibling-unique name recorded in the creator's catalog.
    name: String,
    /// Slash-separated names from the root; `None` below an unnamed creator.
    path: Option<String>,
    settled: AtomicBool,
    /// Whether the first turn has asked its model, or ended before.
    begun: AtomicBool,
    /// Whether the parent still has to hear how the current work ended.
    unreported: watch::Sender<bool>,
    /// Event count at which the current run of work began.
    output_start: AtomicUsize,
    /// Event count when the child last messaged its parent.
    messaged_parent_at: Mutex<Option<usize>>,
    /// The starter awaits the result itself, so the parent gets no notice.
    /// Later work sent to the child reports to the parent again.
    to_caller: AtomicBool,
    /// Another program does the work, and this chat only shows it.
    shown: bool,
    structured: Option<structured::StructuredRun>,
    _composer: Arc<AgentTurnComposer>,
    /// Keeps the child's agent-preset binding alive until the record drops.
    _preset_scope: Option<BoundPresetScope>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChildKind {
    Usual,
    /// It can ask the person for permission.
    Asking,
    /// See [`ChildRecord::shown`]. Its questions are those of the program.
    Shown,
}

impl ChildRecord {
    fn has_work(&self) -> bool {
        // Input a stopped or failed turn left behind waits for the next message
        // and is no work.
        !self.settled.load(Ordering::SeqCst) || self.agent.when_idle().now_or_never().is_none()
    }

    /// Whether [`NativeSubagentService::resume_child`] can bring the child back.
    fn comes_back(&self) -> bool {
        let own = self.agent.events_from(self.agent.inherited_event_count().get() as usize);
        matches!(
            fold_subagent_descriptor(&own),
            Ok(Some(SubagentDescriptorData::Continuable(data)))
                if data.persona.is_none() && data.tool_filter.is_none()
        )
    }

    /// Output and stop reason of the work since `output_start`.
    fn result(&self) -> SubagentResult {
        let events = self.agent.events();
        let epoch = events
            .get(self.output_start.load(Ordering::SeqCst)..)
            .unwrap_or_default();
        let stop_reason = epoch_stop_reason(epoch);
        let structured = self.structured.as_ref().map(|run| run.captured());
        let unanswered = matches!(structured, Some(None)) && stop_reason == SubagentStopReason::Completed;
        SubagentResult {
            output: final_assistant_output(epoch).unwrap_or_default(),
            structured: structured.flatten(),
            diagnostic: ending_diagnostic(epoch),
            // A plain text answer is not the result that was asked for.
            stop_reason: if unanswered { SubagentStopReason::Error } else { stop_reason },
        }
    }

    /// Waits until no turn runs or is about to start.
    async fn when_done(&self) {
        loop {
            self.agent.when_idle().await;
            if !self.agent.inbox_state().has_pending() {
                return;
            }
            // Input that starts a turn has reserved it by now. Without one, the
            // last turn ended before it read the input.
            dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            if self.agent.when_idle().now_or_never().is_some() {
                return;
            }
        }
    }

    /// The facts of [`Self::result`] once the child has no work left.
    async fn settled_result(&self) -> Result<Value, String> {
        self.when_done().await;
        dsh_prelude::serde_json::to_value(self.result()).map_err(|error| error.to_string())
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

/// Why the last turn failed or was stopped, for whoever awaits the result.
fn ending_diagnostic(epoch: &[EventEnvelope]) -> Option<String> {
    let end = fold_consumed_work(epoch).end?;
    let reason = &end.data["reason"];
    match reason["kind"].as_str()? {
        "error" => {
            let error = &reason["error"];
            let status = match &error["status"] {
                Value::Null => String::new(),
                status => format!("; HTTP status: {status}"),
            };
            Some(format!("Subagent failure (code: {}{status})", error["code"].as_str().unwrap_or("UNKNOWN")))
        }
        "aborted" if reason["reason"]["kind"] == "user" => {
            Some("The user stopped this subagent.".to_owned())
        }
        _ => None,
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

/// Hears `subagent/start` and `subagent/end` with the tree root's id and the
/// `SubagentRunInfo` or `SubagentRunEndInfo` value.
type RunObserver = Arc<dyn Fn(&str, &'static str, Value) + Send + Sync>;

/// One stretch of a child's work, announced from start to end.
struct AnnouncedRun {
    root: SessionId,
    info: Value,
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

type LeadElsewhere = Arc<dyn Fn(UserMessage) + Send + Sync>;

/// A host that shows chats and unloads children that are done.
#[async_trait]
pub trait ChildResidency: Send + Sync {
    /// Whether a child without work has to stay loaded, as while its chat is open.
    fn keeps(&self, child: &Agent) -> bool;
    /// Take what only a loaded child can tell. Its log is saved.
    async fn unloading(&self, _child: &SessionId) {}
    fn unloaded(&self, child: &SessionId);
    /// Whether more subagents would slow the whole computer down.
    fn short_of_memory(&self) -> bool {
        false
    }
}

/// How many results of unloaded children stay readable by id.
const KEPT_RESULTS: usize = 256;

/// Native activation-owned subagent service. Tree membership is keyed by the
/// exact live `Arc<Agent>` allocations in the canonical registry; callers
/// cannot forge ownership with only a session id.
pub struct NativeSubagentService {
    agents: LiveAgentRegistry,
    persistence: SessionPersistenceRuntime,
    turn_composition: TurnCompositionServices,
    host: OnceLock<SubagentHost>,
    services: OnceLock<dsh_cordis::WeakServices>,
    max_depth: AtomicUsize,
    max_active: AtomicUsize,
    providers: Mutex<HashMap<String, worker_providers::Entry>>,
    plugin_runs: worker_providers::Runs,
    children: Mutex<HashMap<String, Arc<ChildRecord>>>,
    /// Children another program runs, until they finish.
    outside: Mutex<HashMap<String, Arc<OutsideChild>>>,
    outside_engine: OnceLock<Arc<dyn OutsideSubagents>>,
    /// Chats led by a program outside DSH, with what hears their subagents.
    leads: Mutex<HashMap<SessionId, LeadElsewhere>>,
    names: SiblingNameReservations<String>,
    /// The names in each live parent's log, read up to an event.
    known_names: Mutex<HashMap<SessionId, KnownNames>>,
    start_lock: dsh_prelude::tokio::sync::Mutex<()>,
    /// Order messages to a child, its unloading and its return. A child uses
    /// the lock its id hashes to, and nobody holds two.
    child_locks: [dsh_prelude::tokio::sync::Mutex<()>; 64],
    residency: OnceLock<Box<dyn ChildResidency>>,
    kept_results: Mutex<VecDeque<(String, Value)>>,
    places: places::Places,
    closing_roots: Mutex<Vec<std::sync::Weak<Agent>>>,
    observers: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
    run_observers: Mutex<Vec<RunObserver>>,
    place_observers: Mutex<Vec<Arc<dyn Fn() + Send + Sync>>>,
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
    /// The task label of a child that runs in this process.
    pub label: Option<String>,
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
        let tools = turn_composition.tool_registry.clone();
        let service = Arc::new(Self {
            agents,
            persistence,
            turn_composition,
            host: OnceLock::new(),
            services: OnceLock::new(),
            max_depth: AtomicUsize::new(max_depth),
            max_active: AtomicUsize::new(max_active),
            providers: Mutex::new(HashMap::new()),
            plugin_runs: Default::default(),
            children: Mutex::new(HashMap::new()),
            outside: Mutex::new(HashMap::new()),
            outside_engine: OnceLock::new(),
            leads: Mutex::new(HashMap::new()),
            names: SiblingNameReservations::default(),
            known_names: Mutex::default(),
            start_lock: dsh_prelude::tokio::sync::Mutex::new(()),
            child_locks: std::array::from_fn(|_| Default::default()),
            residency: OnceLock::new(),
            kept_results: Mutex::default(),
            places: Default::default(),
            closing_roots: Mutex::new(Vec::new()),
            observers: Mutex::new(Vec::new()),
            run_observers: Mutex::new(Vec::new()),
            place_observers: Mutex::new(Vec::new()),
            approval_pinned: AtomicBool::new(false),
        });
        structured::install(&tools, &service);
        service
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

    /// Unload children that are done from now on, as `residency` allows.
    pub fn bind_residency(&self, residency: Box<dyn ChildResidency>) {
        let _ = self.residency.set(residency);
    }

    /// Look up the profile's other services when a child starts.
    pub(super) fn bind_services(&self, services: dsh_cordis::WeakServices) {
        let _ = self.services.set(services);
    }

    /// Refuse a child whose Session the parent's chat and the profile's
    /// projections would not see. Plan mode and goals read those projections on
    /// every step, so such a child fails inside its first turn.
    fn require_connected(&self, parent: &Agent) -> Result<(), String> {
        let storage = self.persistence();
        if !storage.holds(&parent.id()) {
            return Err(
                "the subagent was not started: subagents are not connected to the storage of this chat"
                    .to_owned(),
            );
        }
        let projections = self.services.get().and_then(|services| {
            services.get::<SessionProjectionRuntime>("sessionProjectionRuntime")
        });
        if projections.is_some_and(|projections| !storage.projects_into(&projections)) {
            return Err(
                "the subagent was not started: the storage of this chat is not connected to the session projections"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// Let another program run independent subtasks when the user chose it.
    pub fn bind_outside(&self, engine: Arc<dyn OutsideSubagents>) -> Result<(), String> {
        self.outside_engine
            .set(engine)
            .map_err(|_| "outside subagent engine already bound".to_owned())
    }

    fn outside_children(&self) -> Vec<Arc<OutsideChild>> {
        self.outside
            .lock()
            .expect("outside subagents poisoned")
            .values()
            .cloned()
            .collect()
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
                let mut composition = self.turn_composition.clone();
                // Without a host, children use the profile's own model providers.
                if let Some(runtime) = self
                    .services
                    .get()
                    .and_then(|services| services.get::<LlmRuntime>(LLM_RUNTIME_SERVICE_KEY))
                {
                    composition.model =
                        llm_runtime_model(runtime, OpenAiCompletionsModelAdapter::nvidia_nim());
                }
                AgentTurnComposer::install(child.clone(), composition)
            })
    }

    /// The name other tree members use for `agent`.
    fn address_of(&self, agent: &Arc<Agent>) -> String {
        agent_address(self.path_of(agent).as_deref(), agent.id().as_str())
    }

    /// Change the limits that later delegations are checked against.
    pub fn set_limits(&self, max_depth: usize, max_active: usize) {
        let depth = self.max_depth.swap(max_depth, Ordering::Relaxed);
        let active = self.max_active.swap(max_active, Ordering::Relaxed);
        if (depth, active) == (max_depth, max_active) {
            return;
        }
        self.publish_mutation();
        self.announce_places();
    }

    /// Record whether the approval capability is composed, so delegated
    /// children are seeded with the `never` approval policy.
    pub fn set_approval_pinned(&self, composed: bool) {
        self.approval_pinned.store(composed, Ordering::SeqCst);
    }

    /// Capture the delegation policy the parent's log carries: its explicit
    /// sandbox mode, an Auto or Full access permission preset, and the
    /// approval pin. Deployment defaults are never captured.
    fn delegated_policies(
        &self,
        parent_events: &[dsh_core::events::EventEnvelope],
        kind: ChildKind,
    ) -> DelegatedPolicyOverrides {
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
            approval_policy: match kind {
                ChildKind::Asking | ChildKind::Shown => last("approval/policy", "policy"),
                ChildKind::Usual => self.approval_pinned.load(Ordering::SeqCst).then(|| "never".to_owned()),
            },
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

    /// Hear the start and end of every child's work. The observer must not wait.
    pub fn observe_runs(&self, observer: impl Fn(&str, &'static str, Value) + Send + Sync + 'static) {
        self.run_observers
            .lock()
            .expect("subagent run observers poisoned")
            .push(Arc::new(observer));
    }

    /// Hand what the subagents of `chat` report or say to it to `hear`, so no
    /// turn of the chat's own model starts. `hear` must not wait.
    pub fn lead_elsewhere(&self, chat: SessionId, hear: impl Fn(UserMessage) + Send + Sync + 'static) {
        self.leads
            .lock()
            .expect("subagent leads poisoned")
            .insert(chat, Arc::new(hear));
    }

    /// Hand what the subagents of `chat` say to the chat itself again.
    pub fn lead_here(&self, chat: &SessionId) {
        self.leads.lock().expect("subagent leads poisoned").remove(chat);
    }

    pub fn leads_elsewhere(&self, chat: &SessionId) -> bool {
        self.lead_of(chat).is_some()
    }

    fn lead_of(&self, chat: &SessionId) -> Option<LeadElsewhere> {
        self.leads.lock().expect("subagent leads poisoned").get(chat).cloned()
    }

    fn publish_run(&self, root: &SessionId, name: &'static str, info: &Value) {
        let observers = self
            .run_observers
            .lock()
            .expect("subagent run observers poisoned")
            .clone();
        for observer in observers {
            observer(root.as_str(), name, info.clone());
        }
    }

    /// The oracle `subagent/start`: one epoch's identity, shared by its end.
    fn announce_run(
        &self,
        root: &SessionId,
        provider: &str,
        parent: &Agent,
        child: &SessionId,
        local: bool,
    ) -> AnnouncedRun {
        let info = json!({
            "runId": dsh_prelude::uuid::Uuid::new_v4().to_string(),
            "provider": provider,
            "parentSessionId": parent.id().to_string(),
            "id": child.to_string(),
            "local": local,
        });
        self.publish_run(root, "subagent/start", &info);
        AnnouncedRun { root: root.clone(), info }
    }

    /// The oracle `subagent/end`, after the parent was told.
    fn announce_end(&self, run: AnnouncedRun, result: &SubagentResult) {
        let mut info = run.info;
        info["stopReason"] = json!(result.stop_reason);
        if !result.output.is_empty() {
            info["lastAssistantMessage"] = json!(result.output);
        }
        self.publish_run(&run.root, "subagent/end", &info);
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
        let outside = self.outside_children();
        let children = self.children.lock().expect("subagent children poisoned");
        let ancestors = |parent: &Arc<Agent>, root_id: &SessionId| {
            let mut ancestors = Vec::new();
            let mut current = parent.id().to_string();
            let mut seen = HashSet::new();
            while seen.insert(current.clone()) && current != root_id.to_string() {
                ancestors.push(current.clone());
                let Some(parent_record) = children.get(&current) else {
                    break;
                };
                current = parent_record.parent.id().to_string();
            }
            ancestors
        };
        let live = children.values().map(|record| SubagentChildLink {
            child_id: record.agent.id().to_string(),
            parent_id: record.parent.id().to_string(),
            root_id: record.root_id.to_string(),
            ancestors: ancestors(&record.parent, &record.root_id),
            name: record.name.clone(),
            label: Some(record.label.clone()),
            path: record.path.clone(),
        });
        let outside = outside.iter().map(|child| SubagentChildLink {
            child_id: child.id.to_string(),
            parent_id: child.parent.id().to_string(),
            root_id: child.root_id.to_string(),
            ancestors: ancestors(&child.parent, &child.root_id),
            name: child.name.clone(),
            label: None,
            path: child.path.clone(),
        });
        live.chain(outside).collect()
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
            .map(worker_providers::Entry::snapshot)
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
    /// at its next step; an idle target starts a turn. A target that is not
    /// live, as after a restart, is brought back once it is known to belong
    /// to the sender's tree.
    pub async fn send_message(
        self: &Arc<Self>,
        sender: Arc<Agent>,
        target_id: &str,
        content: Value,
    ) -> Result<String, String> {
        let _child = self.child_lock(target_id).await;
        let target = self.member(&sender, target_id).await?;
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

    /// Make a member of the sender's tree use `selection` from its next step on.
    pub async fn select_model(
        self: &Arc<Self>,
        sender: &Arc<Agent>,
        target_id: &str,
        selection: &ModelSelection,
    ) -> Result<(), String> {
        let _child = self.child_lock(target_id).await;
        let target = self.member(sender, target_id).await?;
        target.select_model(selection).map_err(|error| error.to_string())
    }

    /// Another member of the sender's tree, brought back when it is not live.
    async fn member(self: &Arc<Self>, sender: &Arc<Agent>, target_id: &str) -> Result<Arc<Agent>, String> {
        if !self.exact_live(sender) {
            return Err("subagent tree access requires the exact live caller".into());
        }
        let shown = |target: &str| {
            let children = self.children.lock().expect("subagent children poisoned");
            children.get(target).is_some_and(|record| record.shown)
        };
        if self.outside_child(target_id).is_some() || shown(target_id) {
            return Err(format!(
                "subagent \"{target_id}\" runs outside DSH and does not take messages; wait for its result"
            ));
        }
        if sender.id().as_str() == target_id {
            return Err("send_message requires another agent in the subagent tree".into());
        }
        let sender_root = self.root_of(sender.clone())?;
        let target_key = SessionId::from(target_id.to_owned());
        let target = match self.agents.get(&target_key) {
            Some(target) => target,
            None => {
                self.assert_stored_member(&target_key, &sender_root.id()).await?;
                self.live_child(&target_key).await.map_err(|error| match error {
                    SubagentPromptError::NotResumable => format!(
                        "subagent \"{target_id}\" has no supported continuation state and cannot be resumed; choose a different target"
                    ),
                    SubagentPromptError::Unauthorized => not_a_member(target_id),
                    SubagentPromptError::Unavailable(error) => error,
                })?
            }
        };
        let target_root = self.root_of(target.clone())?;
        if sender_root.id() != target_root.id() {
            return Err("subagent message target is outside the sender's tree".into());
        }
        Ok(target)
    }

    /// Oracle `resolveCreationAncestry`: follow the stored creators of a child
    /// that is not live up to `root`. Every creator must list the child below
    /// it. Nothing is brought back here.
    async fn assert_stored_member(&self, target: &SessionId, root: &SessionId) -> Result<(), String> {
        let mut child = target.clone();
        let mut seen = HashSet::from([child.clone()]);
        loop {
            let header = match self.agents.get(&child) {
                Some(agent) => agent.header(),
                None => {
                    let stored = self.persistence().inspect_session(&child).await;
                    stored.map_err(|_| format!("subagent \"{child}\" is unavailable"))?.meta
                }
            };
            let creator = header.parent_session.filter(|_| header.origin == Some(SessionOrigin::Subagent));
            let creator = creator.ok_or_else(|| not_a_member(target.as_str()))?;
            if !seen.insert(creator.clone()) {
                return Err("cyclic subagent creation ancestry".into());
            }
            let listed = self.read_catalog(&creator).await.map_err(|error| error.message)?;
            if !listed.iter().any(|entry| entry.id() == &child) {
                return Err("subagent is absent from its creator catalog".into());
            }
            if creator == *root {
                return Ok(());
            }
            child = creator;
        }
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
        if let Some(hear) = self.lead_of(&target.id()) {
            hear(message);
            return Ok(());
        }
        let record = self.record_of(target);
        if record
            .as_ref()
            .and_then(|record| record.structured.as_ref())
            .is_some_and(|run| !run.accepts_input())
        {
            return Err(
                "subagent is submitting or has submitted its structured result; the message was not accepted"
                    .into(),
            );
        }
        let restarted = record.filter(|record| record.settled.swap(false, Ordering::SeqCst));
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
                record.to_caller.store(false, Ordering::SeqCst);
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
        let _child = self.child_lock(child_id).await;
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
                .filter(|_| inspection.meta.origin == Some(SessionOrigin::Subagent));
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
        if cold.is_empty() && live.header().origin != Some(SessionOrigin::Subagent) {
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
        let root = self.root_of(parent.clone()).map_err(SubagentPromptError::Unavailable)?;
        self.assert_admitting(&root).map_err(SubagentPromptError::Unavailable)?;
        if let Some(agent) = self.agents.get(child_id) {
            return Ok(agent);
        }
        let unavailable = |error: String| SubagentPromptError::Unavailable(error);
        self.require_connected(&parent).map_err(unavailable)?;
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
            provider: descriptor.provider,
            label: descriptor.label,
            name: name.unwrap_or_else(|| child_id.to_string()),
            path,
            settled: AtomicBool::new(true),
            begun: AtomicBool::new(true),
            unreported: watch::Sender::new(false),
            output_start: AtomicUsize::new(child.session().len()),
            messaged_parent_at: Mutex::new(None),
            to_caller: AtomicBool::new(false),
            shown: false,
            structured: None,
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
        if let Some(child) = self.outside_child(target_id) {
            child.cancel.cancel();
            return Ok(());
        }
        let target = self.exact_live_by_id(target_id)?;
        target
            .cancel(dsh_core_agent::CancelCause::User, true)
            .map_err(|error| error.to_string())
    }

    /// Stop one child's turn for a person. A child that is not live is left alone.
    pub fn interrupt_child(&self, child_id: &str) -> Result<(), String> {
        match self.agents.get(&SessionId::from(child_id.to_owned())) {
            _ if self.outside_child(child_id).is_some() => self.interrupt(child_id),
            Some(child) if child.header().origin == Some(SessionOrigin::Subagent) => self.interrupt(child_id),
            _ => Ok(()),
        }
    }

    /// Dispose one exact child activation and forget its tree membership.
    pub fn dispose_member(&self, child_id: &str) -> Result<(), String> {
        if let Some(child) = self.outside_child(child_id) {
            child.dropped.store(true, Ordering::SeqCst);
            child.cancel.cancel();
            return Ok(());
        }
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

    /// Dispose exactly this activation, not a later one with the same id.
    fn dispose_record(&self, record: &Arc<ChildRecord>) {
        let mut children = self.children.lock().expect("subagent children poisoned");
        let before = children.len();
        children.retain(|_, current| !Arc::ptr_eq(current, record));
        let removed = children.len() != before;
        drop(children);
        if removed {
            self.agents.dispose_if_same(&record.agent);
            self.publish_mutation();
        }
    }

    async fn child_lock(&self, child_id: &str) -> dsh_prelude::tokio::sync::MutexGuard<'_, ()> {
        use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};
        let hash = BuildHasherDefault::<DefaultHasher>::default().hash_one(child_id);
        self.child_locks[hash as usize % self.child_locks.len()].lock().await
    }

    /// Unload every child that is done and that its host lets go.
    pub async fn unload_finished(&self) {
        let done: Vec<_> = {
            let children = self.children.lock().expect("subagent children poisoned");
            children.values().filter(|record| !record.has_work()).cloned().collect()
        };
        for record in done {
            self.unload_done(record).await;
        }
    }

    /// Unload a child that is done, as the TypeScript host does: save and close
    /// its log and let go of its agent. The next message brings it back. Its
    /// parent may have waited only for this child.
    async fn unload_done(&self, record: Arc<ChildRecord>) {
        let mut next = Some(record);
        while let Some(record) = next {
            if !self.unload(&record).await {
                return;
            }
            next = self.record_of(&record.parent);
        }
    }

    async fn unload(&self, record: &Arc<ChildRecord>) -> bool {
        let Some(residency) = self.residency.get() else { return false };
        let id = record.agent.id();
        let _child = self.child_lock(id.as_str()).await;
        if !self.may_unload(residency.as_ref(), record) || !record.comes_back() {
            return false;
        }
        // Disposal drops what the log does not hold yet. The check follows
        // again, since saving yields.
        if let Err(error) = self.persistence().flush_session(&record.agent.session()).await {
            eprintln!("[subagent] \"{id}\" stays loaded because it could not be saved: {error}");
            return false;
        }
        residency.unloading(&id).await;
        let result = dsh_prelude::serde_json::to_value(record.result());
        let starts = self.start_lock.lock().await;
        if !self.may_unload(residency.as_ref(), record) {
            return false;
        }
        if let Ok(result) = result {
            let mut kept = self.kept_results.lock().expect("subagent results poisoned");
            kept.retain(|(child, _)| child != id.as_str());
            kept.push_back((id.to_string(), result));
            let extra = kept.len().saturating_sub(KEPT_RESULTS);
            kept.drain(..extra);
        }
        self.dispose_record(record);
        drop(starts);
        // The child can come back only once its log is closed.
        if let Err(error) = self.persistence().close_session(&id).await {
            eprintln!("[subagent] closing the log of \"{id}\" failed: {error}");
        }
        residency.unloaded(&id);
        true
    }

    fn may_unload(&self, residency: &dyn ChildResidency, record: &Arc<ChildRecord>) -> bool {
        let agent = &record.agent;
        let leads = |parent: &Arc<Agent>| Arc::ptr_eq(parent, agent);
        !record.shown
            && !record.has_work()
            && !*record.unreported.borrow()
            && !agent.inbox_state().has_pending()
            && self.record_of(agent).is_some_and(|current| Arc::ptr_eq(&current, record))
            && !self.children.lock().expect("subagent children poisoned").values().any(|child| leads(&child.parent))
            && !self.outside_children().iter().any(|child| leads(&child.parent))
            && !residency.keeps(agent)
    }

    /// Targeted recursive drain of selected creation branches under one parent.
    pub async fn drain_children(&self, parent: Arc<Agent>, ids: &[String]) -> Result<(), String> {
        if !self.exact_live(&parent) {
            return Err("subagent tree access requires the exact live caller".into());
        }
        let selected: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let branch = parent.id().to_string();
        let targets = self
            .children_snapshot()
            .into_iter()
            .filter(|link| {
                selected.contains(link.child_id.as_str())
                    && (link.parent_id == branch || link.root_id == branch || link.ancestors.contains(&branch))
            })
            .map(|link| link.child_id)
            .collect::<Vec<_>>();
        for child_id in targets {
            self.dispose_member(&child_id)?;
        }
        Ok(())
    }

    /// Await one child's settlement and return its closing output facts,
    /// mirroring the oracle activation `result` promise.
    pub async fn activation_result(&self, child_id: &str) -> Result<Value, String> {
        if let Some(child) = self.outside_child(child_id) {
            let mut done = child.done.subscribe();
            let result = done.wait_for(Option::is_some).await.map_err(|error| error.to_string())?;
            let result = result.as_ref().ok_or("the subagent has no result")?;
            return Ok(json!({
                "childId": child_id,
                "stopReason": result.stop_reason.as_str(),
                "output": result.output,
            }));
        }
        let record = self
            .children
            .lock()
            .expect("subagent children poisoned")
            .get(child_id)
            .cloned();
        let mut value = match record {
            Some(record) => record.settled_result().await?,
            None => self
                .kept_results
                .lock()
                .expect("subagent results poisoned")
                .iter()
                .find(|(child, _)| child == child_id)
                .map(|(_, result)| result.clone())
                .ok_or_else(|| format!("subagent activation \"{child_id}\" is not resident"))?,
        };
        value["childId"] = json!(child_id);
        Ok(value)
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
        providers.insert(provider.name.clone(), worker_providers::Entry::native(provider));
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

    /// Claim a name no other child of `parent` has.
    fn reserve_name(
        &self,
        parent: &Agent,
        requested: Option<&str>,
    ) -> Result<SiblingNameReservation<String>, String> {
        let id = parent.id();
        let mut known = self.known_names.lock().expect("known subagent names poisoned");
        if !known.contains_key(&id) {
            known.retain(|parent, _| self.agents.get(parent).is_some());
        }
        let known = known.entry(id.clone()).or_default();
        known.read(parent)?;
        self.names
            .reserve(id.to_string(), &known.names, requested)
            .map_err(|error| error.message)
    }

    /// Read one parent's direct-child catalog, preferring the live Session.
    async fn read_catalog(&self, id: &SessionId) -> Result<Vec<SubagentCatalogEntry>, CatalogReadError> {
        if let Some(agent) = self.agents.get(id) {
            let inherited = agent.inherited_event_count();
            return agent.session().read_events(|events| catalog_from_events(inherited, events));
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
            |id| self.agents.get(id).is_some() || self.outside_child(id.as_str()).is_some(),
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

    fn outside_child(&self, id: &str) -> Option<Arc<OutsideChild>> {
        self.outside.lock().expect("outside subagents poisoned").get(id).cloned()
    }

    /// Places taken in the tree of `root` and how many it has.
    pub(super) fn capacity(&self, root: &SessionId) -> Value {
        json!({ "running": self.active_in_tree(root), "limit": self.max_active.load(Ordering::Relaxed) })
    }

    fn max_active(&self) -> usize {
        self.max_active.load(Ordering::Relaxed)
    }

    /// Whether this child has work left.
    pub fn child_works(&self, child_id: &str) -> bool {
        self.outside_child(child_id).is_some()
            || self
                .children
                .lock()
                .expect("subagent children poisoned")
                .get(child_id)
                .is_some_and(|record| record.has_work())
    }

    fn active_in_tree(&self, root: &SessionId) -> usize {
        let outside = self.outside_children().iter().filter(|child| child.root_id == *root).count();
        outside + self.plugin_runs.pending(root) + self.children
            .lock()
            .expect("subagent children poisoned")
            .values()
            .filter(|record| record.root_id == *root && !record.shown && record.has_work())
            .count()
    }

    /// Start the read-only chat `child_id` for an agent that another program
    /// runs under `parent`. The program answers the chat's turn, and tells the
    /// parent itself how the agent ended.
    pub async fn show_run(
        self: &Arc<Self>,
        parent: Arc<Agent>,
        child_id: &str,
        label: &str,
        prompt: &str,
    ) -> Result<(), String> {
        let request = json!({
            "childId": child_id,
            "label": label,
            "prompt": [{ "type": "text", "text": prompt }],
            "delivery": "caller",
            // The program has limits of its own.
            "maxDepth": u32::MAX,
        });
        self.start_owned(parent, request, None, ChildKind::Shown).await.map(drop)
    }

    /// Start one continuable in-process child and return the oracle-shaped
    /// activation receipt after the first prompt has been durably admitted.
    pub async fn start_activation(
        self: &Arc<Self>,
        parent: Arc<Agent>,
        request: Value,
    ) -> Result<Value, String> {
        self.start_owned(parent, request, None, ChildKind::Usual).await
    }

    /// Like [`Self::start_activation`], for a child that asks the person for
    /// permission whenever its parent would.
    pub async fn start_asking(
        self: &Arc<Self>,
        parent: Arc<Agent>,
        request: Value,
    ) -> Result<Value, String> {
        self.start_owned(parent, request, None, ChildKind::Asking).await
    }

    async fn start_owned(
        self: &Arc<Self>,
        parent: Arc<Agent>,
        request: Value,
        owner: Option<(&str, &str)>,
        kind: ChildKind,
    ) -> Result<Value, String> {
        let shown = kind == ChildKind::Shown;
        // Before the first wait: what the parent does from here on is not the child's.
        let fork_count = fork_event_count(&parent);
        let _start_permit = self.start_lock.lock().await;
        if !self.exact_live(&parent) {
            return Err("subagent creation requires the exact live parent agent".into());
        }
        let root = self.root_of(parent.clone())?;
        self.assert_admitting(&root)?;
        let provider_name = request
            .get("provider")
            .and_then(Value::as_str)
            .unwrap_or("spawn")
            .to_owned();
        let entry = self
            .providers
            .lock()
            .expect("subagent providers poisoned")
            .get(&provider_name)
            .cloned()
            .ok_or_else(|| format!("subagent provider \"{provider_name}\" is not registered"))?;
        let provider = &entry.descriptor;
        if entry.registration() != owner.map(|(id, _)| id) {
            return Err(format!("subagent provider \"{provider_name}\" changed during startup; retry the delegation"));
        }
        if owner.is_some() {
            dsh_subagent_subagent::units::u021a::assert_subagent_max_depth_value(&request["maxDepth"])?;
        }
        // The `subagent` tool's own tasks. A workflow delivers to its caller,
        // and a persona, a structured answer or `backend: "dsh"` needs a DSH child.
        let outside = self.outside_engine.get().filter(|engine| {
            owner.is_none() && provider_name == "spawn"
                && request["delivery"] == "parent"
                && request.get("agentPreset").is_none()
                && request.get("outputSchema").is_none()
                && request["backend"] != "dsh"
                && engine.chosen()
        });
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
        if let Some(schema) = request.get("outputSchema") {
            assert_object_json_schema(schema).map_err(|error| error.to_string())?;
        }
        if request.get("maxDepth").is_some() && !provider.capabilities.depth_limit {
            return Err(format!(
                "subagent provider \"{provider_name}\" does not support the \"depthLimit\" capability"
            ));
        }
        let depth = usize::try_from(parent.delegation_depth()).ok()
            .and_then(|value| value.checked_add(1))
            .filter(|value| *value as u64 <= dsh_core::ids::MAX_SAFE_INTEGER)
            .ok_or_else(|| "invalid subagent depth".to_owned())?;
        let max_depth = request
            .get("maxDepth")
            .and_then(Value::as_u64)
            .map(|value| value as usize)
            .unwrap_or_else(|| self.max_depth.load(Ordering::Relaxed));
        if outside.is_none() && provider.capabilities.depth_limit && depth > max_depth {
            return Err(format!(
                "subagent maximum depth {max_depth} reached; complete this work with the current agents"
            ));
        }
        let root_id = root.id();
        let max_active = self.max_active.load(Ordering::Relaxed);
        if !shown && self.active_in_tree(&root_id) >= max_active {
            return Err(format!(
                "subagent limit reached (active child limit: {}); wait for an existing child to finish or complete this work with the current agents",
                max_active
            ));
        }
        if let Some((fn_id, run_id)) = owner.filter(|_| !entry.continuable()) {
            let ticket = self.plugin_runs.reserve(run_id, &root)?;
            // Only the reservation survives the callback. Other starts and
            // synchronous registration/disposal must remain reentrant.
            drop(_start_permit);
            return self.start_plugin_run(parent, request, fn_id, run_id, ticket).await;
        }
        let child_id = request
            .get("childId")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| dsh_prelude::uuid::Uuid::new_v4().to_string());
        let child_session_id = SessionId::from(child_id.clone());
        if self.agents.get(&child_session_id).is_some()
            || self.outside_child(&child_id).is_some()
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
        let requested = request.get("name").and_then(Value::as_str);
        let reservation = self.reserve_name(&parent, requested)?;
        let name = reservation.name().to_owned();
        let path = join_agent_path(self.path_of(&parent).as_deref(), Some(&name));
        let prompt = request
            .get("prompt")
            .cloned()
            .ok_or_else(|| "subagent activation requires prompt".to_owned())?;
        // The parent may have moved to a worktree since its header was written.
        let cwd = worker_providers::resolve_cwd(&parent, request["cwd"].as_str()).ok();
        if let Some(engine) = outside {
            let child = Arc::new(OutsideChild {
                id: child_session_id,
                parent,
                root_id,
                name,
                path,
                cancel: CancellationToken::new(),
                dropped: AtomicBool::new(false),
                done: watch::Sender::new(None),
            });
            self.outside
                .lock()
                .expect("outside subagents poisoned")
                .insert(child_id, child.clone());
            self.publish_mutation();
            // The child holds its place, so others can start meanwhile.
            drop(_start_permit);
            let task = OutsideTask {
                parent: child.parent.clone(),
                prompt: prompt_texts(&prompt),
                cwd: cwd.unwrap_or_default(),
                options: request.get("agentOptions").cloned().unwrap_or_else(|| json!({})),
                cancel: child.cancel.clone(),
            };
            return self.start_outside(engine.clone(), child, task, label, reservation).await;
        }
        // Validate and serialize before creating a Session or a live Agent.
        let mut message = create_agent_message(
            parent.id(),
            &self.address_of(&parent),
            content_blocks(prompt)?,
        );
        let to_caller = request["delivery"] == "caller";
        if !to_caller {
            message.content = with_result_delivery_guidance(message.content);
        }
        let message_id = message.id.clone();
        let message = durable_message(&message)?;
        self.require_connected(&parent)?;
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
        self.assert_admitting(&root)?;
        let (seed, inherited) = if provider.inherits_parent_context {
            if let Some(last) = fork_count.checked_sub(1) {
                let seed = build_fork_seed_events(&parent_events, last as u64)
                    .map_err(|error| error.to_string())?;
                let inherited = Some(
                    SessionLogOffset::try_from(fork_count as u64)
                        .map_err(|error| error.to_string())?,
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
        let (provider, model, reasoning_effort) = child_route(
            (inherited_provider, inherited_model, inherited_effort),
            (override_provider, override_model, override_effort),
        );
        let options = AgentOptions {
            provider,
            model,
            reasoning_effort,
            max_tokens: overrides
                .get("maxTokens")
                .and_then(Value::as_u64)
                .or(parent_options.max_tokens),
        };
        options.validate()?;
        let descriptor = if shown {
            SubagentDescriptorData::OneShot(OneShotSubagentDescriptorData {
                version: SUBAGENT_DESCRIPTOR_VERSION,
                mode: "one-shot".to_owned(),
                provider: provider_name.clone(),
                label: Some(label.clone()),
            })
        } else {
            snapshot_subagent_descriptor(ContinuableSubagentDescriptorInput {
                mode: "continuable".to_owned(),
                provider: provider_name.clone(),
                label: label.clone(),
                agent_provider: options.provider.clone(),
                agent_model: options.model.clone(),
                agent_reasoning_effort: options.reasoning_effort.clone(),
                persona: None,
                tool_filter: None,
            })
            .map(SubagentDescriptorData::Continuable)?
        };
        // Same order as the TypeScript creation window: explicit preset
        // selection, descriptor, then delegated policy, before registration.
        let mut creation_events = Vec::new();
        if let Some(preset) = &requested_preset {
            creation_events.push(("agent-preset/selected", json!({ "agentPreset": preset })));
        }
        creation_events.push(("subagent/descriptor", descriptor_append_payload(&descriptor)));
        creation_events.extend(fresh_child_policy_events(
            &self.delegated_policies(&parent_events, kind),
        ));
        let session = self
            .persistence()
            .create_session_with_seed(header, seed, inherited, None)
            .await
            .map_err(|error| error.to_string())?;
        // No work may be delivered after a drain marked this exact root.
        // Close the new writer on any failure before agent ownership transfers.
        let prepare = (|| -> Result<Arc<Agent>, String> {
            self.assert_admitting(&root)?;
            if !self.exact_live(&parent) {
                return Err("subagent creation requires the exact live parent agent".into());
            }
            let child = Agent::compose_with_scope(session.clone(), options, scope_key)
                .map_err(|error| error.to_string())?;
            // Input that was queued at the cut is the parent's alone.
            child.clear_inbox().map_err(|error| error.to_string())?;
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
            self.agents.register(child.clone()).map_err(|error| error.to_string())?;
            Ok(child)
        })();
        let child = match prepare {
            Ok(child) => child,
            Err(error) => {
                self.persistence().close_session(&child_session_id).await.map_err(|close| {
                    format!("{error}; closing unpublished subagent failed: {close}")
                })?;
                return Err(error);
            }
        };
        let structured = match request.get("outputSchema").map(|schema| {
            structured::StructuredRun::attach(&self.turn_composition, scope_key, schema)
        }) {
            None => None,
            Some(Ok(run)) => Some(run),
            Some(Err(error)) => {
                self.agents.dispose_if_same(&child);
                return Err(error);
            }
        };
        let composer = self.install_composer(&child);
        let record = Arc::new(ChildRecord {
            agent: child.clone(),
            parent: parent.clone(),
            root_id,
            provider: provider_name.clone(),
            label: label.clone(),
            name: name.clone(),
            path: path.clone(),
            settled: AtomicBool::new(false),
            begun: AtomicBool::new(shown),
            unreported: watch::Sender::new(false),
            output_start: AtomicUsize::new(child.session().len()),
            messaged_parent_at: Mutex::new(None),
            to_caller: AtomicBool::new(to_caller),
            shown,
            structured,
            _composer: composer,
            _preset_scope: preset_scope,
        });
        self.children
            .lock()
            .expect("subagent children poisoned")
            .insert(child_id.clone(), record.clone());
        self.follow_beginning(&record);
        let admission = (|| -> Result<(), String> {
            self.assert_admitting(&root)?;
            child.followup(message).map_err(|error| error.to_string())?;
            let (id, created_at) = (child_session_id.clone(), child.header().created_at);
            let entry = if shown {
                establish_one_shot_catalog_child_data(id, created_at, label.clone())
            } else {
                establish_catalog_child_data(id, created_at, label.clone(), name.clone())
            };
            parent
                .append_event("subagent/catalog", entry)
                .map_err(|error| error.to_string())?;
            Ok(())
        })();
        if let Err(error) = admission {
            self.children.lock().expect("subagent children poisoned")
                .retain(|_, current| !Arc::ptr_eq(current, &record));
            self.agents.dispose_if_same(&child);
            self.publish_mutation();
            return Err(error);
        }
        drop(reservation);
        self.publish_mutation();
        if let Some((_, run_id)) = owner {
            self.plugin_runs.own(run_id, &record);
        }
        self.spawn_settlement_observer(record);
        Ok(json!({
            "id": child_id,
            "name": agent_address(path.as_deref(), &child_id),
            "messageId": message_id,
            "provider": provider_name,
            "local": true,
        }))
    }

    async fn start_outside(
        self: &Arc<Self>,
        engine: Arc<dyn OutsideSubagents>,
        child: Arc<OutsideChild>,
        task: OutsideTask,
        label: String,
        reservation: SiblingNameReservation<String>,
    ) -> Result<Value, String> {
        // Also runs when the caller gives up while the program starts.
        let unstarted = Unstarted(self.clone(), Some(child.clone()));
        let run = engine.start(task).await?;
        let cataloged = child.parent.append_event(
            "subagent/catalog",
            establish_external_catalog_child_data(
                child.id.clone(),
                dsh_prelude::chrono::Utc::now().timestamp_millis().max(0) as u64,
                label,
                child.name.clone(),
            ),
        );
        if let Err(error) = cataloged {
            child.cancel.cancel();
            run.finish().await;
            return Err(error.to_string());
        }
        unstarted.keep();
        drop(reservation);
        let receipt = json!({
            "id": child.id,
            "name": agent_address(child.path.as_deref(), child.id.as_str()),
            "provider": engine.provider(),
            "local": false,
        });
        let announced = self.announce_run(&child.root_id, engine.provider(), &child.parent, &child.id, false);
        let service = self.clone();
        dsh_prelude::tokio::spawn(async move {
            let result = run.finish().await;
            service.forget_outside(&child);
            child.done.send_replace(Some(result.clone()));
            if !child.dropped.load(Ordering::SeqCst) {
                let notice = create_settlement_message(
                    child.id.clone(),
                    &agent_address(child.path.as_deref(), child.id.as_str()),
                    &result,
                    false,
                    false,
                );
                service.tell_parent(&child.parent, child.id.as_str(), &notice);
            }
            service.announce_end(announced, &result);
        });
        Ok(receipt)
    }

    fn forget_outside(&self, child: &OutsideChild) {
        self.outside
            .lock()
            .expect("outside subagents poisoned")
            .remove(child.id.as_str());
        self.publish_mutation();
    }

    fn spawn_settlement_observer(self: &Arc<Self>, record: Arc<ChildRecord>) {
        let service = self.clone();
        record.unreported.send_replace(true);
        let announced = self.announce_run(
            &record.root_id,
            &record.provider,
            &record.parent,
            &record.agent.id(),
            true,
        );
        dsh_prelude::tokio::spawn(async move {
            record.when_done().await;
            if !record.settled.swap(true, Ordering::SeqCst) {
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
            }
            record.unreported.send_replace(false);
            service.places.freed.notify_waiters();
            service.announce_end(announced, &record.result());
            service.unload_done(record).await;
        });
    }

    fn report_completion(&self, record: &Arc<ChildRecord>) {
        if record.to_caller.load(Ordering::SeqCst) {
            return;
        }
        let notice = create_settlement_message(
            record.agent.id(),
            &agent_address(record.path.as_deref(), record.agent.id().as_str()),
            &record.result(),
            true,
            record.closed_with_message(),
        );
        self.tell_parent(&record.parent, record.agent.id().as_str(), &notice);
    }

    /// Tell a parent how its child ended: now when it is idle, else at its next step.
    fn tell_parent(&self, parent: &Arc<Agent>, child_id: &str, notice: &impl dsh_prelude::serde::Serialize) {
        let delivered = durable_message(notice).and_then(|message| {
            if let Some(hear) = self.lead_of(&parent.id()) {
                hear(message);
                return Ok(());
            }
            if parent.status() == AgentRuntimeStatus::Idle {
                parent.followup(message)
            } else {
                parent.steer(message)
            }
            .map_err(|error| error.to_string())
        });
        if let Err(error) = delivered {
            eprintln!("[subagent] \"{child_id}\" settlement notice was not delivered to its parent: {error}");
        }
    }

    fn assert_admitting(&self, root: &Arc<Agent>) -> Result<(), String> {
        if !self.exact_live(root) {
            return Err("subagent creation requires the exact live parent agent".into());
        }
        let roots = self.closing_roots.lock().expect("subagent closing roots poisoned");
        if roots.iter().any(|entry| entry.as_ptr() == Arc::as_ptr(root)) {
            return Err(format!("subagent tree \"{}\" is draining; the operation was not admitted", root.id()));
        }
        Ok(())
    }

    pub async fn drain_descendants(&self, root: Arc<Agent>) -> Result<(), String> {
        if !self.exact_live(&root) || !Arc::ptr_eq(&self.root_of(root.clone())?, &root) {
            return Ok(());
        }
        // rc.4 closingRoots is a WeakSet of exact root allocations, not IDs.
        // Keep the fence after teardown; a replacement with this ID is new.
        {
            let mut roots = self.closing_roots.lock().expect("subagent closing roots poisoned");
            roots.retain(|entry| entry.strong_count() > 0);
            if !roots.iter().any(|entry| entry.as_ptr() == Arc::as_ptr(&root)) {
                roots.push(Arc::downgrade(&root));
            }
        }
        // Barrier for native local admissions (including preset/session awaits).
        // External starts release this permit only after reserving a ticket.
        // Never wait for callbacks or disposal while holding the permit.
        let (draining, outside, children) = {
            let _permit = self.start_lock.lock().await;
            let draining = self.plugin_runs.tree_runs(&root);
            let belongs = |parent: &Arc<Agent>| Arc::ptr_eq(parent, &root)
                || self.root_of(parent.clone()).is_ok_and(|owner| Arc::ptr_eq(&owner, &root));
            let outside = self.outside_children().into_iter()
                .filter(|child| belongs(&child.parent)).collect::<Vec<_>>();
            let records = self.children.lock().expect("subagent children poisoned")
                .values().cloned().collect::<Vec<_>>();
            let children = records.into_iter().filter(|record| belongs(&record.parent)).collect::<Vec<_>>();
            (draining, outside, children)
        };
        for child in &outside {
            child.dropped.store(true, Ordering::SeqCst);
            child.cancel.cancel();
        }
        for ticket in &draining { ticket.cancel(); }
        for child in &children { self.agents.dispose_if_same(&child.agent); }
        self.children.lock().expect("subagent children poisoned")
            .retain(|_, record| !children.iter().any(|old| Arc::ptr_eq(old, record)));
        self.publish_mutation();
        for ticket in draining { ticket.join().await; }
        Ok(())
    }

    /// Close every child that is, or descends from, one of the stopped
    /// `sessions`. Their parents hear nothing of it. Admission stays open, so a
    /// stopped chat that stays live can start children again.
    pub async fn dispose_stopped(&self, sessions: &[String]) {
        use dsh_prelude::tokio::time::{Duration, timeout};
        const STOP_GRACE: Duration = Duration::from_secs(5);
        let stopped = |id: &String| sessions.contains(id);
        let (runs, outside, children) = {
            // A child that is just being started is stopped as well.
            let _permit = timeout(STOP_GRACE, self.start_lock.lock()).await.ok();
            let selected = self.children_snapshot().into_iter()
                .filter(|link| stopped(&link.child_id) || stopped(&link.root_id) || link.ancestors.iter().any(stopped))
                .map(|link| link.child_id)
                .collect::<HashSet<_>>();
            let runs = sessions.iter()
                .filter_map(|id| self.agents.get(&SessionId::from(id.clone())))
                .flat_map(|root| self.plugin_runs.tree_runs(&root)).collect::<Vec<_>>();
            let outside = self.outside_children().into_iter()
                .filter(|child| selected.contains(child.id.as_str())).collect::<Vec<_>>();
            let children = self.children.lock().expect("subagent children poisoned").values()
                .filter(|record| selected.contains(record.agent.id().as_str())).cloned().collect::<Vec<_>>();
            (runs, outside, children)
        };
        for child in &outside {
            child.dropped.store(true, Ordering::SeqCst);
            child.cancel.cancel();
        }
        for run in &runs { run.cancel(); }
        for child in &children {
            child.settled.store(true, Ordering::SeqCst);
            if !child.agent.is_settled() {
                let _ = child.agent.cancel(dsh_core_agent::CancelCause::Parent, false);
            }
        }
        let quiet = async {
            for run in &runs { run.join().await; }
            for child in &children { child.agent.when_idle().await; }
        };
        if timeout(STOP_GRACE, quiet).await.is_err() {
            eprintln!("[subagent] a subagent of a stopped chat did not end in time; it is closed anyway");
        }
        for child in &children {
            if let Err(error) = self.flush(&child.agent).await {
                eprintln!("[subagent] saving \"{}\" before it closes failed: {error}", child.agent.id());
            }
            self.dispose_record(child);
        }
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
            for ticket in self.plugin_runs.tree_runs(&root) {
                observed = true;
                ticket.join().await;
            }
            let outside = self.outside_children();
            for child in outside.iter().filter(|child| child.root_id == root_id) {
                observed = true;
                let _ = child.done.subscribe().wait_for(Option::is_some).await;
            }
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
                // The notice can start the root's next turn.
                let mut unreported = child.unreported.subscribe();
                if *unreported.borrow_and_update() {
                    observed = true;
                    let _ = unreported.wait_for(|unreported| !unreported).await;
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

/// Takes an outside child back out of the tree unless its start was published.
struct Unstarted(Arc<NativeSubagentService>, Option<Arc<OutsideChild>>);

impl Unstarted {
    fn keep(mut self) {
        self.1 = None;
    }
}

impl Drop for Unstarted {
    fn drop(&mut self) {
        if let Some(child) = self.1.take() {
            child.cancel.cancel();
            self.0.forget_outside(&child);
            child.done.send_replace(Some(SubagentResult {
                output: Vec::new(),
                structured: None,
                diagnostic: None,
                stop_reason: SubagentStopReason::Error,
            }));
        }
    }
}

/// The text of a prompt, one entry for each block.
fn prompt_texts(prompt: &Value) -> Vec<String> {
    match prompt {
        Value::String(text) => vec![text.clone()],
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| block["text"].as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn not_a_member(id: &str) -> String {
    format!("agent \"{id}\" is not a member of this subagent tree")
}

/// The names of one parent's children, so that a new one does not read the
/// whole log again.
#[derive(Default)]
struct KnownNames {
    /// How many events were read.
    read: usize,
    names: HashSet<String>,
}

impl KnownNames {
    fn read(&mut self, parent: &Agent) -> Result<(), String> {
        let inherited = parent.inherited_event_count();
        parent.session().read_events(|events| {
            // The Session was opened again with a shorter log.
            if events.len() < self.read {
                *self = Self::default();
            }
            let listed = catalog_from_events(inherited, &events[self.read..]);
            self.names.extend(catalog_names(&listed.map_err(|error| error.message)?));
            self.read = events.len();
            Ok(())
        })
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

/// How many of its parent's events a fork inherits: all of them, but for the
/// step in progress with its whole batch of tool calls.
fn fork_event_count(parent: &Agent) -> usize {
    let count = parent.event_count();
    for index in (0..count).rev() {
        match parent.event_at(index).map(|event| event.kind).as_deref() {
            Some("step/start") => return index,
            Some("step/end" | "turn/start" | "turn/end") => break,
            _ => {}
        }
    }
    count
}

type ChildRoute = (Option<String>, Option<String>, Option<String>);

/// Oracle `resolveChildAgentOptions` route fields: the request's provider,
/// model and effort over the parent's, dropping the parent's effort only when
/// the resolved route differs from the parent's and the request names no
/// effort of its own.
fn child_route(parent: ChildRoute, requested: ChildRoute) -> ChildRoute {
    let provider = requested.0.or_else(|| parent.0.clone());
    let model = requested.1.or_else(|| parent.1.clone());
    let route_changed = provider != parent.0 || model != parent.1;
    let effort = if route_changed && requested.2.is_none() {
        None
    } else {
        requested.2.or(parent.2)
    };
    (provider, model, effort)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn child_effort_follows_the_resolved_route() {
        let some = |value: &str| Some(value.to_owned());
        let parent = || (some("cmdcode"), some("v4"), some("max"));
        // Naming the parent's own route keeps its effort.
        assert_eq!(
            child_route(parent(), (some("cmdcode"), some("v4"), None)),
            (some("cmdcode"), some("v4"), some("max")),
        );
        // A different model without an effort drops it.
        assert_eq!(
            child_route(parent(), (None, some("v4-flash"), None)),
            (some("cmdcode"), some("v4-flash"), None),
        );
        // An explicit effort always wins.
        assert_eq!(
            child_route(parent(), (some("other"), None, some("low"))),
            (some("other"), some("v4"), some("low")),
        );
        assert_eq!(
            child_route(parent(), (None, None, None)),
            (some("cmdcode"), some("v4"), some("max")),
        );
    }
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

    /// The service with the registry its one live agent, `parent`, is in.
    pub(in super::super) async fn service_with_registry(
        root: &std::path::Path,
    ) -> (Arc<NativeSubagentService>, LiveAgentRegistry, Arc<Agent>) {
        let (service, parent) = service_with_parent(root).await;
        let agents = service.agents.clone();
        (service, agents, parent)
    }

    async fn service_with_parent(
        root: &std::path::Path,
    ) -> (Arc<NativeSubagentService>, Arc<Agent>) {
        service_with_model(root, Arc::new(ReplyModel)).await
    }

    pub(super) async fn service_with_model(
        root: &std::path::Path,
        model: Arc<dyn ModelAdapter>,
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
        let composition = TurnCompositionServices::new(model, Arc::new(ToolRegistry::new()));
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
            .map(|event| (event.kind.as_str(), &*event.data))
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
        let captured = service.delegated_policies(&parent.events(), ChildKind::Usual);
        assert_eq!(captured, DelegatedPolicyOverrides::default());

        service.set_approval_pinned(true);
        append(&parent, "approval/policy", json!({ "policy": "ask" }));
        for (kind, policy) in [(ChildKind::Usual, "never"), (ChildKind::Asking, "ask")] {
            let captured = service.delegated_policies(&parent.events(), kind);
            assert_eq!(captured.approval_policy.as_deref(), Some(policy));
        }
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

    pub(super) async fn settlement_notice(parent: &Arc<Agent>) -> Value {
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

    fn storage(root: &std::path::Path) -> SessionPersistenceRuntime {
        SessionPersistenceRuntime::new(Arc::new(
            JsonlSessionPersistence::open_root(root, JsonlCompression::None).unwrap(),
        ))
    }

    fn catalog_rows(parent: &Agent) -> usize {
        parent.events().iter().filter(|event| event.kind == "subagent/catalog").count()
    }

    /// Only what was added to the parent's log is read for the next name.
    #[tokio::test]
    async fn a_name_in_the_log_is_not_given_again() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_parent(root.path()).await;
        let listed = |name: &str| {
            let data = json!({ "version": 3, "childId": name, "childCreatedAt": 7, "mode": "continuable",
                "label": "Dig", "name": name });
            parent
                .session()
                .append(SessionEventInput {
                    kind: "subagent/catalog".into(),
                    data,
                    surface_op: None,
                    source_event_seqs: None,
                    ignorable: None,
                    time: None,
                })
                .unwrap();
        };
        let named = |requested| service.reserve_name(&parent, requested).map(|name| name.name().to_owned());
        listed("agent-1");
        assert_eq!(named(None).unwrap(), "agent-2", "the reservation ends with the test's call");
        listed("agent-2");
        listed("digger");
        assert_eq!(named(None).unwrap(), "agent-3");
        assert!(named(Some("digger")).is_err());
        assert_eq!(service.known_names.lock().unwrap()[&parent.id()].read, parent.event_count());
    }

    /// A Host that never binds its storage gets an error that says so, and the
    /// parent's chat shows no child. Binding it makes the same request work.
    #[tokio::test]
    async fn children_run_on_the_bound_host() {
        let root = tempfile::tempdir().unwrap();
        let host_root = tempfile::tempdir().unwrap();
        let (host_service, parent) = service_with_parent(host_root.path()).await;
        let host = host_service.persistence.clone();
        let service = NativeSubagentService::new(
            host.agents(),
            storage(root.path()),
            TurnCompositionServices::new(Arc::new(ReplyModel), Arc::new(ToolRegistry::new())),
            3,
            4,
        );
        service
            .register_provider(SubagentProviderDescriptor::spawn("spawn"))
            .unwrap();
        let request = json!({ "prompt": "a", "label": "Probe", "childId": "probe" });
        let refused = service
            .start_activation(parent.clone(), request.clone())
            .await
            .unwrap_err();
        assert_eq!(
            refused,
            "the subagent was not started: subagents are not connected to the storage of this chat"
        );
        assert_eq!(catalog_rows(&parent), 0);
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);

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
        let receipt = service.start_activation(parent.clone(), request).await.unwrap();
        let child = SessionId::from(receipt["id"].as_str().unwrap().to_owned());
        assert!(host.holds(&child));
        assert_eq!(catalog_rows(&parent), 1);
        assert_eq!(*composed.lock().unwrap(), vec![child]);
        let notice = settlement_notice(&parent).await;
        assert_eq!(notice["source"]["stopReason"], "completed");
        assert_eq!(notice["content"][1]["text"], "Its closing message:");
        assert_eq!(notice["content"][2]["text"], "done");
    }

    /// Plan mode and goals read the profile's projections. A child whose state
    /// they cannot read is refused before it exists.
    #[tokio::test]
    async fn children_need_the_profiles_projections() {
        struct Projections(Arc<SessionProjectionRuntime>);

        #[async_trait]
        impl dsh_cordis::Plugin for Projections {
            fn name(&self) -> &'static str {
                "test-projections"
            }

            async fn apply(&self, ctx: &dsh_cordis::Context) -> dsh_prelude::anyhow::Result<()> {
                ctx.provide("sessionProjectionRuntime", self.0.clone())?;
                Ok(())
            }
        }

        let root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_parent(root.path()).await;
        let projections = SessionProjectionRuntime::new();
        let mut profile = dsh_cordis::Runtime::new();
        profile.mount(&Projections(projections.clone())).await.unwrap();
        service.bind_services(profile.weak_services());
        let request = json!({ "prompt": "a", "label": "Probe" });
        let refused = service
            .start_activation(parent.clone(), request.clone())
            .await
            .unwrap_err();
        assert_eq!(
            refused,
            "the subagent was not started: the storage of this chat is not connected to the session projections"
        );
        assert_eq!(catalog_rows(&parent), 0);

        service.persistence().install_projection_runtime(projections.clone());
        let receipt = service.start_activation(parent, request).await.unwrap();
        let child = SessionId::from(receipt["id"].as_str().unwrap().to_owned());
        assert!(projections.facade_of(&child).is_some());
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
        // It is still loaded and listed, but takes no place any more.
        assert_eq!(service.children_snapshot().len(), 1);
        assert_eq!(service.capacity(&parent.id()), json!({ "running": 0, "limit": 4 }));
    }

    /// Answers "HOLD" only when it is stopped.
    pub(super) struct HoldModel;

    struct HoldPrepared(ModelRoute);

    #[async_trait]
    impl ModelAdapter for HoldModel {
        async fn prepare(&self, route: &ModelRoute, _: &Cancellation) -> Result<Box<dyn PreparedModel>, Failure> {
            Ok(Box::new(HoldPrepared(route.clone())))
        }
    }

    impl PreparedModel for HoldPrepared {
        fn route(&self) -> &ModelRoute {
            &self.0
        }

        fn stream(self: Box<Self>, request: ModelRequest, signal: Cancellation) -> Result<ModelStream, Failure> {
            if request.messages.iter().any(|entry| format!("{:?}", entry.message).contains("HOLD")) {
                return Ok(stream::pending().boxed());
            }
            Box::new(ReplyPrepared(self.0)).stream(request, signal)
        }
    }

    #[tokio::test]
    async fn a_stopped_child_that_left_input_unread_is_done() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_model(root.path(), Arc::new(HoldModel)).await;
        let request = json!({ "prompt": "HOLD", "label": "one" });
        let receipt = service.start_activation(parent.clone(), request).await.unwrap();
        let id = receipt["id"].as_str().unwrap();
        let child = service.exact_live_by_id(id).unwrap();
        let until = async |what: &dyn Fn() -> bool| {
            for _ in 0..1000 {
                if what() {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            panic!("{:?} {:?}", child.status(), child.inbox_state());
        };
        let reads = || child.status() == AgentRuntimeStatus::Running && !child.inbox_state().has_pending();
        until(&reads).await;
        child.inject_user_message("for the next step", "note").unwrap();
        assert!(service.child_works(id));

        service.interrupt_child(id).unwrap();
        settlement_notice(&parent).await;
        assert!(child.inbox_state().has_pending(), "nobody read it");
        assert!(!service.child_works(id));
        assert_eq!(service.capacity(&parent.id())["running"], 0);

        let more = json!([{ "type": "text", "text": "more" }]);
        service.send_message(parent.clone(), id, more).await.unwrap();
        assert!(service.child_works(id));
        until(&reads).await;
        let read = format!("{:?}", child.session().derive_messages().unwrap());
        assert!(read.contains("for the next step") && read.contains("more"), "{read}");
        service.interrupt_child(id).unwrap();
        until(&|| !service.child_works(id)).await;
    }

    #[tokio::test]
    async fn a_stopped_chat_lets_go_of_all_its_children() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_model(root.path(), Arc::new(HoldModel)).await;
        let start = async |parent: &Arc<Agent>, prompt: &str| {
            let request = json!({ "prompt": prompt, "label": prompt });
            let receipt = service.start_activation(parent.clone(), request).await.unwrap();
            service.exact_live_by_id(receipt["id"].as_str().unwrap()).unwrap()
        };
        let done = start(&parent, "quick").await;
        settlement_notice(&parent).await;
        let busy = start(&parent, "HOLD").await;
        let below = start(&busy, "HOLD").await;
        while [&busy, &below].iter().any(|child| child.status() != AgentRuntimeStatus::Running) {
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        }
        let known = |service: &NativeSubagentService| {
            let mut ids = service.children_snapshot().into_iter().map(|link| link.child_id).collect::<Vec<_>>();
            ids.sort();
            ids
        };
        let before = parent.events().len();

        service.dispose_stopped(&["another chat".to_owned()]).await;
        assert_eq!(known(&service).len(), 3);
        service.dispose_stopped(&[busy.id().to_string()]).await;
        assert_eq!(known(&service), [done.id().to_string()], "a stopped child takes its own along");
        service.dispose_stopped(&["parent".to_owned()]).await;
        assert!(known(&service).is_empty());
        for child in [&busy, &below, &done] {
            assert!(service.agents.get(&child.id()).is_none());
        }
        for child in [&busy, &below] {
            let end = child.events().into_iter().find(|event| event.kind == "turn/end").unwrap();
            assert_eq!(end.data["reason"]["kind"], "aborted");
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(parent.events().len(), before, "the stopped chat hears nothing");

        let next = start(&parent, "quick").await;
        assert_eq!(known(&service), [next.id().to_string()]);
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

    async fn stored_agent(service: &NativeSubagentService, root: &std::path::Path, id: &str) -> Arc<Agent> {
        let id = SessionId::from(id);
        let session = match service.persistence.resume_session(&id).await {
            Ok(session) => session,
            Err(_) => {
                let mut header = SessionHeader::new(id, 1);
                header.cwd = Some(root.display().to_string());
                service.persistence.create_session(header).await.unwrap()
            }
        };
        let options = AgentOptions {
            provider: Some("test".into()),
            model: Some("test".into()),
            ..AgentOptions::default()
        };
        service.agents.activate(session, options).unwrap()
    }

    /// The service as a new process has it: nothing but the stored chats.
    fn restarted(root: &std::path::Path) -> Arc<NativeSubagentService> {
        let backend = JsonlSessionPersistence::open_root(root, JsonlCompression::None).unwrap();
        let runtime = SessionPersistenceRuntime::new(Arc::new(backend));
        let composition = TurnCompositionServices::new(Arc::new(ReplyModel), Arc::new(ToolRegistry::new()));
        let service = NativeSubagentService::new(runtime.agents(), runtime, composition, 3, 4);
        service.register_provider(SubagentProviderDescriptor::spawn("spawn")).unwrap();
        service
    }

    #[tokio::test]
    async fn only_its_own_tree_reaches_a_child_after_a_restart() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent) = service_with_parent(root.path()).await;
        let mut ids = Vec::new();
        for name in ["hi", "sibling"] {
            let task = json!({ "prompt": "a", "label": "Probe", "name": name });
            let receipt = service.start_activation(parent.clone(), task).await.unwrap();
            ids.push(SessionId::from(receipt["id"].as_str().unwrap().to_owned()));
        }
        for id in &ids {
            service.activation_result(id.as_str()).await.unwrap();
        }
        let (hi, sibling) = (ids[0].clone(), ids[1].clone());
        // A chat that names the parent as its own creator is no child of it.
        let mut forged = SessionHeader::new(SessionId::from("forged"), 1);
        forged.cwd = Some(root.path().display().to_string());
        forged.parent_session = Some(parent.id());
        forged.origin = Some(SessionOrigin::Subagent);
        service.persistence.create_session(forged).await.unwrap();
        service.persistence.flush_all().await.unwrap();
        service.persistence.close_all().await.unwrap();
        drop((service, parent));

        let service = restarted(root.path());
        let parent = stored_agent(&service, root.path(), "parent").await;
        let stranger = stored_agent(&service, root.path(), "stranger").await;
        let content = || json!([{ "type": "text", "text": "more" }]);

        let refused = service.send_message(stranger.clone(), hi.as_str(), content()).await.unwrap_err();
        assert_eq!(refused, format!("agent \"{hi}\" is not a member of this subagent tree"));
        let refused = service.send_message(parent.clone(), "stranger", content()).await.unwrap_err();
        assert_eq!(refused, "subagent message target is outside the sender's tree");
        let refused = service.send_message(parent.clone(), "forged", content()).await.unwrap_err();
        assert_eq!(refused, "subagent is absent from its creator catalog");
        for id in [&hi, &sibling, &SessionId::from("forged")] {
            assert!(service.agents.get(id).is_none(), "a refused message brings nothing back");
        }
        // The parent of the closed process is not the live one.
        let stale = stored_agent(&restarted(root.path()), root.path(), "other").await;
        assert!(service.send_message(stale, hi.as_str(), content()).await.unwrap_err().contains("exact live caller"));

        let message = service.send_message(parent.clone(), hi.as_str(), content()).await.unwrap();
        let child = service.agents.get(&hi).expect("the child is live again");
        assert!(service.agents.get(&sibling).is_none(), "only the target is brought back");
        service.activation_result(hi.as_str()).await.unwrap();
        let events = child.events();
        let read = events
            .iter()
            .position(|event| event.kind == "user/message" && event.data["id"] == json!(message))
            .expect("the child read the message");
        assert_eq!(events[read].data["source"]["kind"], "agent-message");
        assert!(events[read..].iter().any(|event| event.kind == "turn/end"));

        // A child reaches a sibling that is not live, and still no other tree.
        service.send_message(child.clone(), sibling.as_str(), content()).await.unwrap();
        assert!(service.agents.get(&sibling).is_some());
        assert!(service.send_message(child, "stranger", content()).await.is_err());
        assert!(service.send_message(stranger, hi.as_str(), content()).await.is_err());
    }

    /// A program that answers once the test lets it.
    struct Elsewhere {
        go: Arc<dsh_prelude::tokio::sync::Notify>,
        seen: Mutex<Vec<(Vec<String>, String, Value)>>,
        chosen: AtomicBool,
        refuses: AtomicBool,
    }
    struct ElsewhereRun(Arc<dsh_prelude::tokio::sync::Notify>, CancellationToken);

    #[async_trait]
    impl super::super::outside_subagents::OutsideRun for ElsewhereRun {
        async fn finish(self: Box<Self>) -> SubagentResult {
            let (text, stop_reason) = tokio::select! {
                _ = self.0.notified() => ("from codex", SubagentStopReason::Completed),
                _ = self.1.cancelled() => ("", SubagentStopReason::Aborted),
            };
            SubagentResult {
                output: content_blocks(json!(text)).unwrap(),
                structured: None,
                diagnostic: None,
                stop_reason,
            }
        }
    }
    #[async_trait]
    impl OutsideSubagents for Elsewhere {
        fn provider(&self) -> &str {
            "elsewhere"
        }
        fn chosen(&self) -> bool {
            self.chosen.load(Ordering::SeqCst)
        }
        async fn start(
            &self,
            task: OutsideTask,
        ) -> Result<Box<dyn super::super::outside_subagents::OutsideRun>, String> {
            if self.refuses.load(Ordering::SeqCst) {
                return Err("not prepared".into());
            }
            self.seen.lock().unwrap().push((task.prompt, task.cwd, task.options));
            Ok(Box::new(ElsewhereRun(self.go.clone(), task.cancel)))
        }
    }

    async fn elsewhere(
        root: &std::path::Path,
    ) -> (Arc<NativeSubagentService>, Arc<Agent>, Arc<Elsewhere>) {
        let (service, parent) = service_with_parent(root).await;
        let engine = Arc::new(Elsewhere {
            go: Default::default(),
            seen: Default::default(),
            chosen: AtomicBool::new(true),
            refuses: AtomicBool::new(false),
        });
        service.bind_outside(engine.clone()).unwrap();
        (service, parent, engine)
    }
    fn task(name: &str) -> Value {
        json!({ "prompt": [{ "type": "text", "text": "look" }], "label": "Probe", "name": name,
            "delivery": "parent", "maxDepth": 0, "agentOptions": { "model": "m" } })
    }

    #[tokio::test]
    async fn an_outside_child_reports_back_and_takes_no_messages() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent, engine) = elsewhere(root.path()).await;
        let receipt = service.start_activation(parent.clone(), task("scout")).await.unwrap();
        let id = receipt["id"].as_str().unwrap().to_owned();
        assert_eq!(receipt, json!({ "id": id, "name": "scout", "provider": "elsewhere", "local": false }));
        assert_eq!(
            *engine.seen.lock().unwrap(),
            [(vec!["look".to_owned()], root.path().display().to_string(), json!({ "model": "m" }))]
        );
        assert!(service.agents.get(&SessionId::from(id.clone())).is_none());
        assert!(service.send_message(parent.clone(), &id, json!("hi")).await.unwrap_err().contains("does not take messages"));
        let mirrored = service.mirror_snapshot();
        assert_eq!(mirrored["children"][0]["childId"], id.as_str());
        let rows = service.list_descendants("parent").await.unwrap();
        assert_eq!((&rows[0]["id"], &rows[0]["path"]), (&json!(id), &json!("scout")));
        let taken = service.start_activation(parent.clone(), task("scout")).await.unwrap_err();
        assert!(taken.contains("already used"), "{taken}");

        let (joined, result, ()) = tokio::join!(
            service.join_tree_work(&parent),
            service.activation_result(&id),
            async {
                tokio::task::yield_now().await;
                engine.go.notify_one();
            }
        );
        assert!(joined.unwrap());
        assert_eq!(result.unwrap()["stopReason"], "completed");
        let notice = settlement_notice(&parent).await;
        assert_eq!(notice["source"]["stopReason"], "completed");
        assert_eq!(notice["content"][2]["text"], "from codex");
        assert!(service.children_snapshot().is_empty());
    }

    #[tokio::test]
    async fn a_shown_run_is_read_only_and_takes_no_place() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent, _engine) = elsewhere(root.path()).await;
        service.set_limits(0, 1);
        service.show_run(parent.clone(), "own-1", "Look around", "Please look.").await.unwrap();
        let events = parent.events();
        let entry = &events.iter().rev().find(|event| event.kind == "subagent/catalog").unwrap().data;
        assert_eq!(
            (&entry["childId"], &entry["mode"], &entry["label"]),
            (&json!("own-1"), &json!("one-shot"), &json!("Look around"))
        );
        let refused = service.send_message(parent.clone(), "own-1", json!("hi")).await.unwrap_err();
        assert!(refused.contains("does not take messages"), "{refused}");
        service.start_activation(parent.clone(), task("scout")).await.unwrap();

        service.activation_result("own-1").await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!parent.inbox_state().has_pending());
    }

    #[tokio::test]
    async fn the_chat_that_started_an_asking_child_shows_what_it_asks_for() {
        use dsh_interaction_user_approval::units::u009c::{AskingSubagent, asking_subagent};
        let root = tempfile::tempdir().unwrap();
        let (service, parent, engine) = elsewhere(root.path()).await;
        engine.chosen.store(false, Ordering::SeqCst);
        let mut request = task("scout");
        request["maxDepth"] = json!(3);
        let receipt = service.start_asking(parent.clone(), request).await.unwrap();
        let child = service.exact_live_by_id(receipt["id"].as_str().unwrap()).unwrap();
        let arguments = r#"{"command":"make install"}"#;
        let call = json!({ "turn": 1, "step": 1, "callId": "c1", "name": "bash", "arguments": arguments });
        append(&child, "tool/call", call);
        let shown = |command: Option<&str>| AskingSubagent {
            parent: "parent".to_owned(),
            title: "Probe".to_owned(),
            command: command.map(str::to_owned),
        };
        assert_eq!(asking_subagent(&child, Some("c1")), Some(shown(Some("make install"))));
        assert_eq!(asking_subagent(&child, None), Some(shown(None)));
        assert_eq!(asking_subagent(&parent, Some("c1")), None);
    }

    #[tokio::test]
    async fn only_the_subagent_tools_own_tasks_leave_dsh() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent, engine) = elsewhere(root.path()).await;
        let mut caller = task("a");
        caller["delivery"] = json!("caller");
        caller["maxDepth"] = json!(3);
        let mut persona = task("b");
        persona["agentPreset"] = json!("reviewer");
        persona["maxDepth"] = json!(3);
        for request in [caller, persona] {
            assert_eq!(service.start_activation(parent.clone(), request).await.unwrap()["local"], true);
        }
        engine.chosen.store(false, Ordering::SeqCst);
        let mut plain = task("c");
        plain["maxDepth"] = json!(3);
        assert_eq!(service.start_activation(parent, plain).await.unwrap()["local"], true);
        assert!(engine.seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn outside_children_stop_count_and_free_their_place() {
        let root = tempfile::tempdir().unwrap();
        let (service, parent, engine) = elsewhere(root.path()).await;
        service.set_limits(3, 1);
        engine.refuses.store(true, Ordering::SeqCst);
        assert_eq!(service.start_activation(parent.clone(), task("scout")).await.unwrap_err(), "not prepared");
        engine.refuses.store(false, Ordering::SeqCst);
        let receipt = service.start_activation(parent.clone(), task("scout")).await.unwrap();
        let full = service.start_activation(parent.clone(), task("other")).await.unwrap_err();
        assert!(full.contains("limit reached"), "{full}");
        service.interrupt(receipt["id"].as_str().unwrap()).unwrap();
        assert_eq!(settlement_notice(&parent).await["source"]["stopReason"], "aborted");
        service.start_activation(parent.clone(), task("other")).await.unwrap();
        let before = parent.events().len();
        service.drain_descendants(parent.clone()).await.unwrap();
        while !service.outside_children().is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert_eq!(parent.events().len(), before);
    }
}
