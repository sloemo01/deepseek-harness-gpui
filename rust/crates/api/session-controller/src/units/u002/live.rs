//! Native live-Agent adapters for API Session activation.
//!
//! The adapter preserves the oracle's object-identity contract: one live
//! registry entry yields one `Arc<Agent>`, and this module's cache yields one
//! `Arc<LiveAgentFacade>` for that exact allocation. Creation and resume use
//! `LiveAgentRegistry::activate` only after a `LiveSession` has already been
//! materialized. Durable persistence load, write leases, cross-process
//! ownership, and Cordis scoped-world setup are not simulated here; they
//! remain explicit neighboring-lane gaps. Token-accounting projections are
//! driven through the canonical session-projection registry.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock, Weak};

use dsh_core::events::{EventEnvelope, SESSION_FORMAT_VERSION};
use dsh_core::ids::{MAX_SAFE_INTEGER, SessionId as CoreSessionId, SessionLogOffset, SessionSeq};
use dsh_core::session_header::{
    SessionHeader as CoreSessionHeader, SessionOrigin as CoreSessionOrigin,
    needs_inherited_seed_marker, validate_inherited_cut,
};
use dsh_core_agent::units::u031b::{AgentOptions, AgentRuntimeStatus};
use dsh_core_agent::{
    Agent, AgentError, AgentLifecycleEdge, CancelCause, InboxTarget, LiveAgentRegistry, UserMessage,
};
use dsh_core_session::units::u023a::{LiveSession, SessionStore};
use dsh_fs_fs::FileSystem;
use dsh_llm_token_meter::breakdown_projection::context_breakdown_projection_definition;
use dsh_llm_token_meter::pressure_projection::context_pressure_projection_definition;
use dsh_llm_token_meter::usage_projection::token_usage_projection_definition;
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::{Value, json};
use dsh_session_session_projection::units::u038a::{
    ProjectionEvent, ProjectionHandle, ProjectionRegistry, SessionView,
};

use crate::units::u002::agent::{
    AgentCompositionRequest, AgentFacade, AgentHostFacade, AgentServiceFailure, ObserveFailure,
    SessionObservation,
};
use crate::units::u002::commands::{
    CommandAgentFacade, CommandAgentResolver, CommandInboxSnapshot, CommandQueuedMessage,
};
use crate::units::u002::composer::{AgentTurnComposer, TurnCompositionServices};
use crate::units::u002::control::{ControlProjectionSource, SessionControlController};
use crate::units::u002::error::RemoteError;
use crate::units::u002::wire::{
    JsonMap, ModelSelection, ProjectionChange, SessionOrigin, SessionProjectionBaseline,
    SessionWireEvent, SessionWireHeader,
};

/// Convert a core Session header into the exact browser wire shape.
pub fn core_header_to_wire(header: &CoreSessionHeader) -> SessionWireHeader {
    SessionWireHeader {
        version: i64::from(header.version),
        id: header.id.as_str().to_owned(),
        created_at: header.created_at as i64,
        cwd: header.cwd.clone(),
        parent_session: header
            .parent_session
            .as_ref()
            .map(|id| id.as_str().to_owned()),
        is_seeded: header.is_seeded,
        origin: header.origin.map(|origin| match origin {
            CoreSessionOrigin::Subagent => SessionOrigin::Subagent,
        }),
        delegation_depth: header.delegation_depth.map(|depth| depth as i64),
        agent_preset: header.agent_preset.clone(),
    }
}

/// Convert a core event envelope into the exact browser wire shape.
pub fn core_event_to_wire(event: &EventEnvelope) -> SessionWireEvent {
    SessionWireEvent {
        event_type: event.kind.clone(),
        seq: event.seq.get() as i64,
        time: event.time,
        data: event.data.clone(),
        ignorable: event.ignorable,
        source_event_seqs: event.source_event_seqs.clone(),
        surface_op: event.surface_op.clone(),
    }
}

/// Convert one wire event back into the core envelope, validating the numeric
/// boundary without interpreting owner-domain payload data.
pub fn wire_event_to_core(event: &SessionWireEvent) -> Result<EventEnvelope, String> {
    if event.seq < 0 {
        return Err(format!(
            "session event seq {} must be non-negative",
            event.seq
        ));
    }
    if event.time.unsigned_abs() > MAX_SAFE_INTEGER {
        return Err("session event time must be a safe integer".into());
    }
    let seq = SessionSeq::try_from(event.seq as u64).map_err(str::to_owned)?;
    Ok(EventEnvelope {
        kind: event.event_type.clone(),
        seq,
        time: event.time,
        data: event.data.clone(),
        ignorable: event.ignorable,
        surface_op: event.surface_op.clone(),
        source_event_seqs: event.source_event_seqs.clone(),
    })
}

/// API Session facade over the identity-bearing live Agent object.
pub struct LiveAgentFacade {
    agent: Arc<Agent>,
    composer: Option<Arc<AgentTurnComposer>>,
}

impl LiveAgentFacade {
    fn new(agent: Arc<Agent>, composition: Option<TurnCompositionServices>) -> Self {
        let composer =
            composition.map(|services| AgentTurnComposer::install(agent.clone(), services));
        Self { agent, composer }
    }

    /// The exact underlying live Agent object.
    pub fn agent(&self) -> Arc<Agent> {
        self.agent.clone()
    }

    /// The composed production turn driver, when present.
    pub fn turn_composer(&self) -> Option<Arc<AgentTurnComposer>> {
        self.composer.clone()
    }

    fn require_composed(&self) -> Result<(), String> {
        self.composer
            .is_some()
            .then_some(())
            .ok_or_else(|| "agent has no production turn composition services".into())
    }

    fn splice_lane(
        &self,
        target: InboxTarget,
        position: usize,
        removed: usize,
        inserted: Vec<UserMessage>,
    ) -> Result<(), String> {
        self.agent
            .splice_inbox(target, position, removed, inserted)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

impl CommandAgentFacade for LiveAgentFacade {
    fn id(&self) -> String {
        self.agent.id().as_str().to_owned()
    }

    fn header(&self) -> SessionWireHeader {
        core_header_to_wire(&self.agent.header())
    }

    fn status(&self) -> String {
        <Self as AgentFacade>::status(self)
    }

    fn session_events(&self) -> Vec<SessionWireEvent> {
        <Self as AgentFacade>::events(self)
    }

    fn inherited_event_count(&self) -> usize {
        <Self as AgentFacade>::inherited_event_count(self)
    }

    fn current_model(&self) -> Option<ModelSelection> {
        self.agent.model_current().map(|selection| ModelSelection {
            provider: selection.provider,
            model: selection.model,
            reasoning_effort: selection.reasoning_effort,
        })
    }

    fn select_model(&self, selection: &ModelSelection) -> Result<(), String> {
        let mut data = dsh_prelude::serde_json::Map::new();
        data.insert("provider".into(), selection.provider.clone().into());
        data.insert("model".into(), selection.model.clone().into());
        if let Some(effort) = &selection.reasoning_effort {
            data.insert("reasoningEffort".into(), effort.clone().into());
        }
        self.agent
            .append_event("model/selection", Value::Object(data))
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn inbox_snapshot(&self) -> CommandInboxSnapshot {
        let state = self.agent.inbox_state();
        let convert = |messages: &[UserMessage]| {
            messages
                .iter()
                .map(|message| CommandQueuedMessage {
                    id: message.id().to_owned(),
                    raw: message.as_value().clone(),
                })
                .collect()
        };
        CommandInboxSnapshot {
            next_turn: convert(&state.next_turn),
            next_step: convert(&state.next_step),
        }
    }

    fn run_maintenance(
        &self,
        operation: &mut dyn FnMut() -> crate::units::u002::error::RemoteResult<
            crate::units::u002::wire::SessionPromptValue,
        >,
    ) -> crate::units::u002::error::RemoteResult<crate::units::u002::wire::SessionPromptValue> {
        operation()
    }

    fn followup(&self, message: Value) -> Result<(), String> {
        self.require_composed()?;
        let message = UserMessage::from_value(message).map_err(|error| error.to_string())?;
        self.agent
            .followup(message)
            .map_err(|error| error.to_string())
    }

    fn steer(&self, message: Value) -> Result<(), String> {
        self.require_composed()?;
        let message = UserMessage::from_value(message).map_err(|error| error.to_string())?;
        self.agent.steer(message).map_err(|error| error.to_string())
    }

    fn replace_inbox(&self, item_id: &str, content: Vec<Value>) -> Result<(), String> {
        let state = self.agent.inbox_state();
        for (target, lane) in [
            (InboxTarget::NextTurn, &state.next_turn),
            (InboxTarget::NextStep, &state.next_step),
        ] {
            if let Some(position) = lane.iter().position(|message| message.id() == item_id) {
                let mut raw = lane[position].as_value().clone();
                raw.as_object_mut()
                    .ok_or_else(|| "inbox message must be an object".to_owned())?
                    .insert("content".into(), Value::Array(content));
                let replacement =
                    UserMessage::from_value(raw).map_err(|error| error.to_string())?;
                return self.splice_lane(target, position, 1, vec![replacement]);
            }
        }
        Err(format!("inbox message \"{item_id}\" not found"))
    }

    fn remove_inbox(&self, item_id: &str) -> Result<(), String> {
        let state = self.agent.inbox_state();
        for (target, lane) in [
            (InboxTarget::NextTurn, &state.next_turn),
            (InboxTarget::NextStep, &state.next_step),
        ] {
            if let Some(position) = lane.iter().position(|message| message.id() == item_id) {
                return self.splice_lane(target, position, 1, Vec::new());
            }
        }
        Err(format!("inbox message \"{item_id}\" not found"))
    }

    fn cancel_user_keep_inbox(&self) -> Result<(), String> {
        self.agent
            .cancel(CancelCause::User, true)
            .map_err(|error| error.to_string())
    }
}

#[async_trait]
impl AgentFacade for LiveAgentFacade {
    fn id(&self) -> String {
        self.agent.id().as_str().to_owned()
    }

    fn header(&self) -> SessionWireHeader {
        core_header_to_wire(&self.agent.header())
    }

    fn events(&self) -> Vec<SessionWireEvent> {
        self.agent.events().iter().map(core_event_to_wire).collect()
    }

    fn inherited_event_count(&self) -> usize {
        self.agent.inherited_event_count().get() as usize
    }

    fn status(&self) -> String {
        match self.agent.status() {
            AgentRuntimeStatus::Idle => "idle",
            AgentRuntimeStatus::Running => "running",
        }
        .to_owned()
    }

    async fn append_event(&self, event_type: &str, data: Value) -> Result<(), String> {
        self.agent
            .append_event(event_type, data)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

#[derive(Default)]
struct FacadeCache {
    by_agent: Mutex<HashMap<usize, Weak<LiveAgentFacade>>>,
}

impl FacadeCache {
    fn facade_for(
        &self,
        agent: Arc<Agent>,
        composition: Option<TurnCompositionServices>,
    ) -> Arc<LiveAgentFacade> {
        let key = Arc::as_ptr(&agent) as *const () as usize;
        let mut cache = self.by_agent.lock().expect("agent facade cache poisoned");
        if let Some(existing) = cache.get(&key).and_then(Weak::upgrade) {
            return existing;
        }
        let facade = Arc::new(LiveAgentFacade::new(agent, composition));
        cache.insert(key, Arc::downgrade(&facade));
        facade
    }
}

/// Source of already-materialized live Sessions.
///
/// This trait is deliberately not a persistence interface. It cannot read a
/// durable log, acquire a writer, or repair a cold tail; implementors return a
/// `LiveSession` after those operations have already happened elsewhere.
pub trait MaterializedSessionProvider: Send + Sync {
    fn materialized_session(&self, session_id: &CoreSessionId) -> Option<LiveSession>;
}

/// Process-local materialized-session index used by composition tests and by
/// integrators that materialize sessions outside the missing persistence lane.
#[derive(Default)]
pub struct MaterializedSessionMap {
    sessions: RwLock<HashMap<CoreSessionId, LiveSession>>,
}

impl MaterializedSessionMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&self, session: LiveSession) -> Option<LiveSession> {
        self.sessions
            .write()
            .expect("materialized session map poisoned")
            .insert(session.id(), session)
    }

    pub fn remove(&self, session_id: &CoreSessionId) -> Option<LiveSession> {
        self.sessions
            .write()
            .expect("materialized session map poisoned")
            .remove(session_id)
    }
}

impl MaterializedSessionProvider for MaterializedSessionMap {
    fn materialized_session(&self, session_id: &CoreSessionId) -> Option<LiveSession> {
        self.sessions
            .read()
            .expect("materialized session map poisoned")
            .get(session_id)
            .cloned()
    }
}

/// Live default-model provider. Unlike a copied value, this seam preserves the
/// oracle's getter semantics: an unconfigured Session follows default changes.
pub trait DefaultModelProvider: Send + Sync {
    fn current_model(&self) -> ModelSelection;
}

impl<F> DefaultModelProvider for F
where
    F: Fn() -> ModelSelection + Send + Sync,
{
    fn current_model(&self) -> ModelSelection {
        self()
    }
}

/// Static default model useful for tests and fixed-profile deployments.
pub struct StaticDefaultModel(pub ModelSelection);

impl DefaultModelProvider for StaticDefaultModel {
    fn current_model(&self) -> ModelSelection {
        self.0.clone()
    }
}

fn options_from_model(model: &ModelSelection) -> AgentOptions {
    AgentOptions {
        provider: Some(model.provider.clone()),
        model: Some(model.model.clone()),
        reasoning_effort: model.reasoning_effort.clone(),
        max_tokens: None,
    }
}

fn writer_held(session_id: &str) -> AgentServiceFailure {
    AgentServiceFailure::AlreadyOwned(format!(
        "session \"{session_id}\" is already owned by an active write handle"
    ))
}

fn activation_error(session_id: &str, error: AgentError) -> AgentServiceFailure {
    match error {
        AgentError::AlreadyRegistered(_) => writer_held(session_id),
        other => AgentServiceFailure::Internal(other.to_string()),
    }
}

fn inherited_count(value: usize) -> Result<SessionLogOffset, String> {
    let value = u64::try_from(value).map_err(|_| "inherited event count exceeds u64".to_owned())?;
    SessionLogOffset::try_from(value).map_err(str::to_owned)
}

fn now_ms() -> i64 {
    dsh_prelude::chrono::Utc::now().timestamp_millis()
}

fn append_constructor_end_seed(
    events: &mut Vec<EventEnvelope>,
    inherited: bool,
) -> Result<(), String> {
    let seq = SessionSeq::try_from(events.len() as u64).map_err(str::to_owned)?;
    events.push(EventEnvelope {
        kind: "session/end-seed".into(),
        seq,
        time: now_ms(),
        data: if inherited {
            json!({ "inherited": true })
        } else {
            json!({})
        },
        ignorable: None,
        surface_op: None,
        source_event_seqs: None,
    });
    Ok(())
}

/// Validate a constructor seed and append the constructor-owned end-seed
/// marker exactly as the oracle `Session.create` snapshot mode does.
fn prepare_constructor_seed(
    header: &CoreSessionHeader,
    seed_events: Option<Vec<EventEnvelope>>,
    supplied_inherited_count: Option<SessionLogOffset>,
) -> Result<Vec<EventEnvelope>, String> {
    header
        .validate(Some(&header.id))
        .map_err(|error| error.to_string())?;
    let has_seed = seed_events.is_some();
    let mut events = seed_events.unwrap_or_default();
    let inherited =
        validate_inherited_cut(header, has_seed, supplied_inherited_count, &events, true)
            .map_err(|error| error.to_string())?;
    if has_seed {
        if needs_inherited_seed_marker(header, &events, inherited) {
            append_constructor_end_seed(&mut events, true)?;
        } else if !header.is_seeded
            && events
                .last()
                .is_none_or(|event| event.kind != "session/end-seed")
        {
            append_constructor_end_seed(&mut events, false)?;
        }
    }
    Ok(events)
}

fn agent_preset_projection(
    header: &CoreSessionHeader,
    events: &[EventEnvelope],
) -> Result<Value, String> {
    let mut preset = header.agent_preset.clone();
    for event in events {
        if event.kind != "agent-preset/selected" {
            continue;
        }
        let Some(selected) = event.data.get("agentPreset").and_then(Value::as_str) else {
            return Err(format!(
                "agent-preset/selected at seq {} requires a string agentPreset",
                event.seq.get()
            ));
        };
        preset = Some(selected.to_owned());
    }
    Ok(preset.map_or(Value::Null, Value::String))
}

fn projection_baseline(
    header: &CoreSessionHeader,
    events: &[EventEnvelope],
    cursor: i64,
    mut values: JsonMap,
) -> Result<SessionProjectionBaseline, String> {
    values.insert(
        "agentPreset".to_owned(),
        agent_preset_projection(header, events)?,
    );
    Ok(SessionProjectionBaseline {
        as_of_seq: cursor,
        values,
    })
}

fn projection_event(event: &EventEnvelope) -> ProjectionEvent {
    ProjectionEvent {
        kind: event.kind.clone(),
        seq: event.seq.get(),
        time: event.time,
        data: event.data.clone(),
        surface_op: event.surface_op.clone(),
    }
}

/// Canonical projection view over one exact live Session object.
struct LiveProjectionSession {
    key: String,
    session: LiveSession,
}

impl LiveProjectionSession {
    fn new(session: &LiveSession) -> Self {
        Self {
            key: session.token().to_string(),
            session: session.clone(),
        }
    }
}

impl SessionView for LiveProjectionSession {
    fn session_key(&self) -> &str {
        &self.key
    }

    fn header(&self) -> Value {
        serde_json::to_value(self.session.header()).unwrap_or(Value::Null)
    }

    fn inherited_event_count(&self) -> u64 {
        self.session.inherited_event_count().get()
    }

    fn seq(&self) -> u64 {
        self.session.len() as u64
    }

    fn event_at(&self, seq: u64) -> Option<ProjectionEvent> {
        self.session
            .event_at(seq)
            .filter(|event| event.seq.get() == seq)
            .map(|event| projection_event(&event))
    }

    fn snapshot_events(&self, start: u64, end: u64) -> Vec<ProjectionEvent> {
        self.session
            .events_range(start, end)
            .into_iter()
            .map(|event| ProjectionEvent {
                kind: event.kind,
                seq: event.seq.get(),
                time: event.time,
                data: event.data,
                surface_op: event.surface_op,
            })
            .collect()
    }
}

struct LiveProjectionAttachment {
    facade: Arc<LiveProjectionSession>,
    session: LiveSession,
    observer_id: u64,
}

impl Drop for LiveProjectionAttachment {
    fn drop(&mut self) {
        self.session.unobserve(self.observer_id);
    }
}

/// Shared projection state behind the Host-wide control stream.
struct LiveProjectionCore {
    registry: ProjectionRegistry,
    attachments: Mutex<HashMap<CoreSessionId, LiveProjectionAttachment>>,
    control: Mutex<Option<Weak<SessionControlController>>>,
}

impl LiveProjectionCore {
    fn attach(self: &Arc<Self>, session: &LiveSession) {
        let facade = Arc::new(LiveProjectionSession::new(session));
        self.registry.notify_session_created(facade.as_ref());
        let registry = self.registry.clone();
        let weak = Arc::downgrade(&facade);
        let observer_id = session.observe(Arc::new(move |event: &EventEnvelope| {
            if let Some(facade) = weak.upgrade() {
                registry
                    .drive(facade.as_ref(), &projection_event(event))
                    .expect("token projection publication failed validation");
            }
        }));
        self.attachments
            .lock()
            .expect("projection attachments poisoned")
            .insert(
                session.id(),
                LiveProjectionAttachment {
                    facade,
                    session: session.clone(),
                    observer_id,
                },
            );
    }

    fn detach(&self, session_id: &CoreSessionId) {
        let attachment = self
            .attachments
            .lock()
            .expect("projection attachments poisoned")
            .remove(session_id);
        if let Some(attachment) = attachment {
            self.registry.drop_session(attachment.facade.session_key());
        }
    }

    fn registry_values(&self, facade: &LiveProjectionSession, temporary: bool) -> JsonMap {
        let snapshot = self
            .registry
            .snapshot(facade, None)
            .expect("token projection snapshot failed validation");
        if temporary {
            self.registry.drop_session(facade.session_key());
        }
        snapshot.values
    }

    fn publish(&self, session_key: &str, changes: &[(String, Value)], seq: u64) {
        let session_id = self
            .attachments
            .lock()
            .expect("projection attachments poisoned")
            .iter()
            .find_map(|(id, attachment)| {
                (attachment.facade.session_key() == session_key).then(|| id.as_str().to_owned())
            });
        let Some(session_id) = session_id else {
            return;
        };
        let control = self
            .control
            .lock()
            .expect("projection control poisoned")
            .as_ref()
            .and_then(Weak::upgrade);
        if let Some(control) = control {
            control.broadcast_projection(
                session_id,
                seq as i64,
                changes
                    .iter()
                    .map(|(key, val)| ProjectionChange {
                        key: key.clone(),
                        val: val.clone(),
                    })
                    .collect(),
            );
        }
    }
}

impl ControlProjectionSource for LiveProjectionCore {
    fn projection_snapshots(&self) -> Vec<crate::units::u002::control::SessionProjectionSnapshot> {
        let attachments = self
            .attachments
            .lock()
            .expect("projection attachments poisoned")
            .values()
            .map(|attachment| (attachment.session.id(), attachment.facade.clone()))
            .collect::<Vec<_>>();
        attachments
            .into_iter()
            .map(|(session_id, facade)| {
                let mut values = self.registry_values(facade.as_ref(), false);
                let session = &facade.session;
                let cursor = session.len() as i64 - 1;
                if let Ok(preset) = agent_preset_projection(&session.header(), &session.events()) {
                    values.insert("agentPreset".to_owned(), preset);
                }
                crate::units::u002::control::SessionProjectionSnapshot {
                    session_id: session_id.as_str().to_owned(),
                    as_of_seq: cursor,
                    values,
                }
            })
            .collect()
    }
}

/// Canonical token-accounting projection runtime attached to live Sessions.
pub struct LiveProjectionRuntime {
    core: Arc<LiveProjectionCore>,
    control: Arc<SessionControlController>,
    _registrations: Vec<ProjectionHandle>,
}

impl LiveProjectionRuntime {
    fn new() -> Arc<Self> {
        let registry = ProjectionRegistry::new();
        let registrations = [
            registry.register(token_usage_projection_definition()),
            registry.register(context_pressure_projection_definition()),
            registry.register(context_breakdown_projection_definition()),
        ]
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .expect("token projection keys are unique");
        let core = Arc::new(LiveProjectionCore {
            registry,
            attachments: Mutex::new(HashMap::new()),
            control: Mutex::new(None),
        });
        let control = Arc::new(SessionControlController::new(core.clone()));
        *core.control.lock().expect("projection control poisoned") = Some(Arc::downgrade(&control));
        let weak = Arc::downgrade(&core);
        core.registry
            .on_event_changed(move |session_key, changes, seq| {
                if let Some(core) = weak.upgrade() {
                    core.publish(session_key, changes, seq);
                }
            });
        Arc::new(Self {
            core,
            control,
            _registrations: registrations,
        })
    }

    fn attach(&self, session: &LiveSession) {
        self.core.attach(session);
    }

    fn detach(&self, session_id: &CoreSessionId) {
        self.core.detach(session_id);
    }

    fn values(&self, session: &LiveSession, temporary: bool) -> JsonMap {
        if temporary {
            let facade = LiveProjectionSession::new(session);
            self.core.registry_values(&facade, true)
        } else {
            let key = session.token().to_string();
            let attachments = self
                .core
                .attachments
                .lock()
                .expect("projection attachments poisoned");
            match attachments
                .values()
                .find(|attachment| attachment.facade.key == key)
            {
                Some(attachment) => self.core.registry_values(attachment.facade.as_ref(), false),
                None => {
                    drop(attachments);
                    let facade = LiveProjectionSession::new(session);
                    self.core.registry_values(&facade, true)
                }
            }
        }
    }

    /// Host-wide live control stream including token-accounting updates.
    pub fn control(&self) -> Arc<SessionControlController> {
        self.control.clone()
    }
}

/// Host adapter over the live Agent registry, a live Session store, and
/// already-materialized cold Sessions.
#[derive(Clone)]
pub struct LiveAgentHost {
    registry: LiveAgentRegistry,
    sessions: SessionStore,
    materialized: Arc<dyn MaterializedSessionProvider>,
    default_model: Arc<dyn DefaultModelProvider>,
    fs: Option<Arc<dyn FileSystem>>,
    facades: Arc<FacadeCache>,
    turn_composition: Option<TurnCompositionServices>,
    projections: Arc<LiveProjectionRuntime>,
}

impl LiveAgentHost {
    pub fn new(
        registry: LiveAgentRegistry,
        materialized: Arc<dyn MaterializedSessionProvider>,
        default_model: Arc<dyn DefaultModelProvider>,
        fs: Option<Arc<dyn FileSystem>>,
    ) -> Self {
        Self::with_session_store(
            registry,
            SessionStore::new(),
            materialized,
            default_model,
            fs,
        )
    }

    pub fn with_session_store(
        registry: LiveAgentRegistry,
        sessions: SessionStore,
        materialized: Arc<dyn MaterializedSessionProvider>,
        default_model: Arc<dyn DefaultModelProvider>,
        fs: Option<Arc<dyn FileSystem>>,
    ) -> Self {
        let projections = LiveProjectionRuntime::new();
        let disposal_sessions = sessions.clone();
        let disposal_projections = projections.clone();
        registry.observe_lifecycle(move |agent, edge| {
            if edge == AgentLifecycleEdge::Disposed {
                let session_id = agent.id();
                disposal_sessions.remove(&session_id);
                disposal_projections.detach(&session_id);
            }
        });
        Self {
            registry,
            sessions,
            materialized,
            default_model,
            fs,
            facades: Arc::new(FacadeCache::default()),
            turn_composition: None,
            projections,
        }
    }

    /// Attach production turn-execution services to every facade this host creates.
    pub fn with_turn_composition(mut self, services: TurnCompositionServices) -> Self {
        self.turn_composition = Some(services);
        self
    }

    /// The underlying identity-preserving registry.
    pub fn live_registry(&self) -> LiveAgentRegistry {
        self.registry.clone()
    }

    /// The live Session store this host enters activated Sessions into.
    pub fn session_store(&self) -> SessionStore {
        self.sessions.clone()
    }

    /// Host-wide live projection control stream for attached Sessions.
    pub fn projection_control(&self) -> Arc<SessionControlController> {
        self.projections.control()
    }

    /// Wrap one exact live Agent through the canonical facade cache.
    pub fn facade_for(&self, agent: Arc<Agent>) -> Arc<LiveAgentFacade> {
        self.facades
            .facade_for(agent, self.turn_composition.clone())
    }

    fn attach_session(&self, session: &LiveSession) -> Result<bool, AgentServiceFailure> {
        let id = session.id();
        if let Some(existing) = self.sessions.get(&id) {
            if existing.object_id() == session.object_id() {
                return Ok(false);
            }
            return Err(writer_held(id.as_str()));
        }
        self.sessions
            .register(session.clone())
            .map_err(|_| writer_held(id.as_str()))?;
        self.projections.attach(session);
        Ok(true)
    }

    fn activate_session(
        &self,
        session: LiveSession,
        options: AgentOptions,
    ) -> Result<Arc<LiveAgentFacade>, AgentServiceFailure> {
        let id = session.id();
        if self.registry.get(&id).is_some() {
            return Err(writer_held(id.as_str()));
        }
        let inserted = self.attach_session(&session)?;
        match self.registry.activate(session, options) {
            Ok(agent) => Ok(self.facade_for(agent)),
            Err(error) => {
                if inserted {
                    self.sessions.remove(&id);
                    self.projections.detach(&id);
                }
                Err(activation_error(id.as_str(), error))
            }
        }
    }

    fn observe_materialized(
        &self,
        session: LiveSession,
        source: crate::units::u002::agent::ObservationSource,
    ) -> Result<SessionObservation, ObserveFailure> {
        let header = session.header();
        let events = session.events();
        let wire_events = events.iter().map(core_event_to_wire).collect::<Vec<_>>();
        let cursor = events
            .last()
            .map(|event| event.seq.get() as i64)
            .unwrap_or(-1);
        let token_values = self.projections.values(
            &session,
            matches!(source, crate::units::u002::agent::ObservationSource::Cold),
        );
        let projections = projection_baseline(&header, &events, cursor, token_values)
            .map_err(ObserveFailure::Internal)?;
        let persisted_event_count = match source {
            crate::units::u002::agent::ObservationSource::Live => None,
            crate::units::u002::agent::ObservationSource::Cold => Some(events.len()),
        };
        Ok(SessionObservation {
            header: core_header_to_wire(&header),
            events: wire_events,
            cursor,
            inherited_event_count: session.inherited_event_count().get() as usize,
            persisted_event_count,
            projections: Some(projections),
            source,
        })
    }
}

#[async_trait]
impl AgentHostFacade for LiveAgentHost {
    fn live_agent(&self, session_id: &str) -> Option<Arc<dyn AgentFacade>> {
        let id = CoreSessionId::from(session_id);
        self.registry
            .get(&id)
            .map(|agent| self.facade_for(agent) as Arc<dyn AgentFacade>)
    }

    fn attached_header(&self, session_id: &str) -> Option<SessionWireHeader> {
        let id = CoreSessionId::from(session_id);
        if let Some(session) = self.sessions.get(&id) {
            return Some(core_header_to_wire(&session.header()));
        }
        self.registry
            .get(&id)
            .map(|agent| core_header_to_wire(&agent.header()))
    }

    async fn observe_session(
        &self,
        session_id: &str,
    ) -> Result<SessionObservation, ObserveFailure> {
        let id = CoreSessionId::from(session_id);
        if let Some(session) = self.sessions.get(&id) {
            return self
                .observe_materialized(session, crate::units::u002::agent::ObservationSource::Live);
        }
        if let Some(agent) = self.registry.get(&id) {
            return self.observe_materialized(
                agent.session(),
                crate::units::u002::agent::ObservationSource::Live,
            );
        }
        let Some(session) = self.materialized.materialized_session(&id) else {
            return Err(ObserveFailure::NotFound(format!(
                "session \"{session_id}\" not found"
            )));
        };
        self.observe_materialized(session, crate::units::u002::agent::ObservationSource::Cold)
    }

    async fn create_agent(
        &self,
        request: AgentCompositionRequest,
    ) -> Result<Arc<dyn AgentFacade>, AgentServiceFailure> {
        let id = CoreSessionId::from(request.session_id.as_str());
        if self.registry.get(&id).is_some() || self.sessions.get(&id).is_some() {
            return Err(writer_held(&request.session_id));
        }
        if self.materialized.materialized_session(&id).is_some() {
            return Err(AgentServiceFailure::Internal(format!(
                "session \"{}\" already exists",
                request.session_id
            )));
        }
        if let (Some((_, parent_end)), Some(inherited)) =
            (&request.parent_source, request.inherited_event_count)
            && *parent_end != inherited
        {
            return Err(AgentServiceFailure::Internal(format!(
                "parent source end {parent_end} does not match inherited event count {inherited}"
            )));
        }
        let seed_events = request
            .seed_events
            .as_ref()
            .map(|events| {
                events
                    .iter()
                    .map(wire_event_to_core)
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()
            .map_err(AgentServiceFailure::Internal)?;
        let inherited = request
            .inherited_event_count
            .map(inherited_count)
            .transpose()
            .map_err(AgentServiceFailure::Internal)?;
        let header = CoreSessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: id.clone(),
            created_at: now_ms().max(0) as u64,
            is_seeded: request.is_seeded,
            cwd: request.cwd.clone(),
            // `parentSource` is persistence lineage, not Session header
            // metadata. Ordinary API forks do not become subagent children.
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: request.agent_preset.clone(),
        };
        let events = prepare_constructor_seed(&header, seed_events, inherited)
            .map_err(AgentServiceFailure::Internal)?;
        let session = LiveSession::new(header, events)
            .map_err(|error| AgentServiceFailure::Internal(error.to_string()))?;
        let facade = self.activate_session(session, options_from_model(&request.model))?;
        Ok(facade as Arc<dyn AgentFacade>)
    }

    async fn resume_agent(
        &self,
        request: AgentCompositionRequest,
    ) -> Result<Arc<dyn AgentFacade>, AgentServiceFailure> {
        let id = CoreSessionId::from(request.session_id.as_str());
        if self.registry.get(&id).is_some() {
            return Err(writer_held(&request.session_id));
        }
        let Some(session) = self.materialized.materialized_session(&id) else {
            return Err(AgentServiceFailure::NotFound(format!(
                "session \"{}\" not found",
                request.session_id
            )));
        };
        if session.id() != id {
            return Err(AgentServiceFailure::Internal(format!(
                "materialized session id \"{}\" does not match requested id \"{}\"",
                session.id(),
                request.session_id
            )));
        }
        let facade = self.activate_session(session, options_from_model(&request.model))?;
        Ok(facade as Arc<dyn AgentFacade>)
    }

    fn current_default_model(&self) -> ModelSelection {
        self.default_model.current_model()
    }

    fn is_blank(&self, agent: &Arc<dyn AgentFacade>) -> bool {
        let events = agent.events();
        let mut open_turn = false;
        let mut last_turn = 0_u64;
        for event in events {
            match event.event_type.as_str() {
                "turn/start" => {
                    open_turn = true;
                    if let Some(turn) = event.data.get("turn").and_then(Value::as_u64) {
                        last_turn = turn;
                    }
                }
                "turn/end" => open_turn = false,
                _ => {}
            }
        }
        !open_turn && last_turn == 0
    }

    async fn canonical_path(&self, path: &str) -> Result<String, String> {
        let Some(fs) = &self.fs else {
            return Ok(path.to_owned());
        };
        fs.resolve(Path::new(path))
            .map(|target| target.key.to_string_lossy().into_owned())
            .map_err(|error| error.to_string())
    }
}

#[async_trait]
impl CommandAgentResolver for LiveAgentHost {
    fn live_agent(&self, session_id: &str) -> Option<Arc<dyn CommandAgentFacade>> {
        let id = CoreSessionId::from(session_id);
        self.registry
            .get(&id)
            .map(|agent| self.facade_for(agent) as Arc<dyn CommandAgentFacade>)
    }

    async fn resolve_agent(
        &self,
        session_id: &str,
    ) -> Result<Arc<dyn CommandAgentFacade>, RemoteError> {
        if let Some(agent) = CommandAgentResolver::live_agent(self, session_id) {
            return Ok(agent);
        }
        let observation = self
            .observe_session(session_id)
            .await
            .map_err(|error| match error {
                ObserveFailure::NotFound(_) => RemoteError::session_not_found(session_id),
                ObserveFailure::Internal(message) => RemoteError::internal(message),
            })?;
        let request = AgentCompositionRequest {
            session_id: session_id.to_owned(),
            cwd: observation.header.cwd,
            seed_events: None,
            parent_source: None,
            inherited_event_count: None,
            agent_preset: observation.header.agent_preset,
            model: self.default_model.current_model(),
            is_seeded: observation.header.is_seeded,
        };
        <Self as AgentHostFacade>::resume_agent(self, request)
            .await
            .map_err(|error| match error {
                AgentServiceFailure::NotFound(message) => RemoteError::new(
                    "session/not-found",
                    message,
                    json!({ "sessionId": session_id }),
                ),
                other => RemoteError::internal(other.to_string()),
            })?;
        CommandAgentResolver::live_agent(self, session_id)
            .ok_or_else(|| RemoteError::internal("activated agent missing from live registry"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u002::agent::{
        AgentHostFacade, ApiSessionAgentController, ApiSessionCreateRequest,
    };
    use dsh_core_session::units::u023a::{SessionEventInput, build_fork_seed_events};

    fn model() -> ModelSelection {
        ModelSelection {
            provider: "fixture".into(),
            model: "fixture-model".into(),
            reasoning_effort: None,
        }
    }

    fn harness() -> (LiveAgentHost, Arc<MaterializedSessionMap>) {
        let sessions = Arc::new(MaterializedSessionMap::new());
        let host = LiveAgentHost::new(
            LiveAgentRegistry::new(),
            sessions.clone(),
            Arc::new(StaticDefaultModel(model())),
            None,
        );
        (host, sessions)
    }

    fn core_header(id: &str) -> CoreSessionHeader {
        CoreSessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: CoreSessionId::from(id),
            created_at: 1,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: None,
        }
    }

    fn composition(id: &str) -> AgentCompositionRequest {
        AgentCompositionRequest {
            session_id: id.into(),
            cwd: Some("/tmp".into()),
            seed_events: None,
            parent_source: None,
            inherited_event_count: None,
            agent_preset: None,
            model: model(),
            is_seeded: false,
        }
    }

    #[tokio::test]
    async fn create_agent_preserves_identity_header_events_and_blankness() {
        let (host, _) = harness();
        let created = host.create_agent(composition("created")).await.unwrap();
        assert_eq!(created.id(), "created");
        assert_eq!(created.header().cwd.as_deref(), Some("/tmp"));
        assert_eq!(created.status(), "idle");
        assert!(host.is_blank(&created));
        created
            .append_event(
                "agent-preset/selected",
                json!({ "agentPreset": "standard" }),
            )
            .await
            .unwrap();
        let events = created.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type, "agent-preset/selected");
        assert_eq!(events[0].seq, 0);

        let again = AgentHostFacade::live_agent(&host, "created").unwrap();
        assert!(Arc::ptr_eq(&created, &again));
        assert_eq!(host.attached_header("created").unwrap().id, "created");
    }

    #[tokio::test]
    async fn turn_start_makes_agent_non_blank() {
        let (host, _) = harness();
        let agent = host.create_agent(composition("started")).await.unwrap();
        agent
            .append_event("turn/start", json!({ "turn": 1 }))
            .await
            .unwrap();
        assert!(!host.is_blank(&agent));
    }

    #[tokio::test]
    async fn absent_filesystem_preserves_requested_spelling_and_model_provider_is_live() {
        let current = Arc::new(Mutex::new(model()));
        let read_current = current.clone();
        let sessions = Arc::new(MaterializedSessionMap::new());
        let host = LiveAgentHost::new(
            LiveAgentRegistry::new(),
            sessions,
            Arc::new(move || read_current.lock().unwrap().clone()),
            None,
        );
        assert_eq!(
            host.canonical_path("relative/request-spelling")
                .await
                .unwrap(),
            "relative/request-spelling"
        );
        current.lock().unwrap().model = "changed".into();
        assert_eq!(host.current_default_model().model, "changed");
    }

    #[tokio::test]
    async fn cold_observation_projects_exact_agent_preset_and_resume_recovers_inbox() {
        let (host, sessions) = harness();
        let session = LiveSession::new(core_header("cold"), vec![]).unwrap();
        let warm = Agent::compose(session.clone(), AgentOptions::default()).unwrap();
        warm.inject_user_message("pending", "user").unwrap();
        warm.append_event(
            "agent-preset/selected",
            json!({ "agentPreset": "standard" }),
        )
        .unwrap();
        drop(warm);
        sessions.insert(session);

        let observation = host.observe_session("cold").await.unwrap();
        assert_eq!(
            observation.source,
            crate::units::u002::agent::ObservationSource::Cold
        );
        assert_eq!(observation.persisted_event_count, Some(2));
        assert_eq!(
            observation.projections.unwrap().values["agentPreset"],
            Value::String("standard".into())
        );

        let resumed = host.resume_agent(composition("cold")).await.unwrap();
        let again = AgentHostFacade::live_agent(&host, "cold").unwrap();
        assert!(Arc::ptr_eq(&resumed, &again));
        let live = host
            .live_registry()
            .get(&CoreSessionId::from("cold"))
            .unwrap();
        assert_eq!(live.inbox_state().next_step.len(), 1);
        let live_observation = host.observe_session("cold").await.unwrap();
        assert_eq!(
            live_observation.source,
            crate::units::u002::agent::ObservationSource::Live
        );
        assert_eq!(live_observation.persisted_event_count, None);
    }

    #[tokio::test]
    async fn token_usage_projection_is_exact_and_control_publishes_replacements() {
        let (host, _) = harness();
        let _agent = host.create_agent(composition("usage-live")).await.unwrap();
        let mut control = host.projection_control().control();
        let baseline = control.recv().await.unwrap();
        let crate::units::u002::wire::SessionControlFrame::Baseline { value } = baseline else {
            panic!("first control frame must be a baseline");
        };
        let initial = &value.projections["usage-live"].values["tokenUsage"];
        assert_eq!(
            *initial,
            json!({
                "uncachedInputTokens": 0,
                "outputTokens": 0,
                "cacheReadTokens": 0,
                "cacheWriteTokens": 0,
            })
        );

        host.live_registry()
            .get(&CoreSessionId::from("usage-live"))
            .unwrap()
            .session()
            .append(SessionEventInput {
                kind: "assistant/message".into(),
                data: json!({
                    "turn": 1,
                    "step": 0,
                    "message": {
                        "id": "assistant-1",
                        "role": "assistant",
                        "content": [],
                        "source": { "kind": "model", "provider": "fixture", "model": "fixture-model" },
                    },
                    "stream": [],
                    "usage": {
                        "inputTokens": 100,
                        "outputTokens": 30,
                        "cacheReadTokens": 40,
                        "cacheWriteTokens": 10,
                    },
                }),
                surface_op: Some(json!("append")),
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .unwrap();
        let first = control.recv().await.unwrap();
        let crate::units::u002::wire::SessionControlFrame::Projection {
            session_id,
            seq,
            changes,
        } = first
        else {
            panic!("assistant settlement must publish a projection frame");
        };
        assert_eq!(session_id, "usage-live");
        assert_eq!(seq, 0);
        let token_usage = changes
            .iter()
            .find(|change| change.key == "tokenUsage")
            .unwrap();
        assert_eq!(
            token_usage.val,
            json!({
                "uncachedInputTokens": 100,
                "outputTokens": 30,
                "cacheReadTokens": 40,
                "cacheWriteTokens": 10,
            })
        );

        host.live_registry()
            .get(&CoreSessionId::from("usage-live"))
            .unwrap()
            .session()
            .append(SessionEventInput {
                kind: "assistant/message".into(),
                data: json!({
                    "turn": 1,
                    "step": 0,
                    "message": {
                        "id": "assistant-2",
                        "role": "assistant",
                        "content": [],
                        "source": { "kind": "model", "provider": "fixture", "model": "fixture-model" },
                    },
                    "stream": [],
                    "usage": { "inputTokens": 50, "outputTokens": 10 },
                }),
                surface_op: Some(json!("append")),
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .unwrap();
        let replacement = control.recv().await.unwrap();
        let crate::units::u002::wire::SessionControlFrame::Projection { changes, .. } = replacement
        else {
            panic!("replacement settlement must publish a projection frame");
        };
        let token_usage = changes
            .iter()
            .find(|change| change.key == "tokenUsage")
            .unwrap();
        assert_eq!(
            token_usage.val,
            json!({
                "uncachedInputTokens": 50,
                "outputTokens": 10,
                "cacheReadTokens": 0,
                "cacheWriteTokens": 0,
            })
        );

        let observation = host.observe_session("usage-live").await.unwrap();
        assert_eq!(
            observation.projections.unwrap().values["tokenUsage"],
            token_usage.val
        );
    }

    #[tokio::test]
    async fn cold_observation_replays_token_usage_projection() {
        let (host, sessions) = harness();
        let session = LiveSession::new(core_header("usage-cold"), vec![]).unwrap();
        session
            .append(SessionEventInput {
                kind: "assistant/message".into(),
                data: json!({
                    "turn": 1,
                    "step": 0,
                    "message": {
                        "id": "assistant-1",
                        "role": "assistant",
                        "content": [],
                        "source": { "kind": "model", "provider": "fixture", "model": "fixture-model" },
                    },
                    "stream": [],
                    "usage": {
                        "inputTokens": 20,
                        "outputTokens": 5,
                        "cacheReadTokens": 7,
                    },
                }),
                surface_op: Some(json!("append")),
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .unwrap();
        sessions.insert(session);

        let observation = host.observe_session("usage-cold").await.unwrap();
        assert_eq!(
            observation.projections.unwrap().values["tokenUsage"],
            json!({
                "uncachedInputTokens": 20,
                "outputTokens": 5,
                "cacheReadTokens": 7,
                "cacheWriteTokens": 0,
            })
        );
    }

    #[tokio::test]
    async fn resume_missing_session_is_not_found() {
        let (host, _) = harness();
        let error = match host.resume_agent(composition("missing")).await {
            Ok(_) => panic!("missing session unexpectedly resumed"),
            Err(error) => error,
        };
        assert!(matches!(error, AgentServiceFailure::NotFound(_)));
        assert_eq!(error.to_string(), "session \"missing\" not found");
    }

    #[tokio::test]
    async fn duplicate_activation_maps_to_writer_held() {
        let (host, _) = harness();
        host.create_agent(composition("owned")).await.unwrap();
        let error = match host.resume_agent(composition("owned")).await {
            Ok(_) => panic!("owned session unexpectedly resumed"),
            Err(error) => error,
        };
        assert!(matches!(error, AgentServiceFailure::AlreadyOwned(_)));
        assert_eq!(
            error.to_string(),
            "session \"owned\" is already owned by an active write handle"
        );
    }

    #[tokio::test]
    async fn invalid_inbox_history_fails_resume_loudly_without_attachment() {
        let (host, sessions) = harness();
        let session = LiveSession::new(core_header("invalid"), vec![]).unwrap();
        session
            .append(SessionEventInput {
                kind: "agent/inbox/spliced".into(),
                data: json!({ "target": "next-turn", "start": 4, "inserted": [] }),
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .unwrap();
        sessions.insert(session);
        let error = match host.resume_agent(composition("invalid")).await {
            Ok(_) => panic!("invalid inbox unexpectedly resumed"),
            Err(error) => error,
        };
        assert!(matches!(error, AgentServiceFailure::Internal(_)));
        assert!(error.to_string().contains("invalid persisted inbox splice"));
        assert!(AgentHostFacade::live_agent(&host, "invalid").is_none());
        assert!(host.attached_header("invalid").is_none());
    }

    #[tokio::test]
    async fn seeded_creation_preserves_inherited_cut_and_parent_lineage() {
        let (host, _) = harness();
        let parent = LiveSession::new(core_header("parent"), vec![]).unwrap();
        parent
            .append(SessionEventInput {
                kind: "turn/start".into(),
                data: json!({ "turn": 1 }),
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: Some(10),
            })
            .unwrap();
        parent
            .append(SessionEventInput {
                kind: "turn/end".into(),
                data: json!({ "turn": 1, "reason": { "kind": "completed" } }),
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: Some(11),
            })
            .unwrap();
        let seed = build_fork_seed_events(&parent.events(), 1).unwrap();
        let inherited = parent.events().len();
        let wire_seed = seed.iter().map(core_event_to_wire).collect::<Vec<_>>();
        let mut request = composition("child");
        request.seed_events = Some(wire_seed);
        request.parent_source = Some(("parent".into(), inherited));
        request.inherited_event_count = Some(inherited);
        request.is_seeded = true;

        let child = host.create_agent(request).await.unwrap();
        assert_eq!(child.inherited_event_count(), inherited);
        assert_eq!(child.header().parent_session, None);
        assert!(child.header().is_seeded);
        assert_eq!(child.events()[inherited].event_type, "session/end-seed");
    }

    #[tokio::test]
    async fn controller_create_and_resolve_share_one_facade_object() {
        let (host, _) = harness();
        let controller = ApiSessionAgentController::new(Arc::new(host), None);
        let created = controller
            .create_session(ApiSessionCreateRequest {
                session_id: Some("reuse-me".into()),
                cwd: "/tmp".into(),
                agent_preset: None,
                reusable: |_| true,
            })
            .await
            .unwrap();
        let resolved = controller.resolve_agent("reuse-me").await.unwrap();
        assert!(Arc::ptr_eq(&created.agent, &resolved));

        let reused = controller
            .create_session(ApiSessionCreateRequest {
                session_id: Some("reuse-me".into()),
                cwd: "/tmp".into(),
                agent_preset: None,
                reusable: |_| true,
            })
            .await
            .unwrap();
        assert!(Arc::ptr_eq(&created.agent, &reused.agent));
    }
}
