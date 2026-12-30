//! Identity-bearing live Agent object and its object-identity-preserving
//! registry.
//!
//! Ported from the oracle contract in `packages/core/agent/src/index.ts`
//! (`AgentRegistry` enter/announce/detach semantics), `runtime-types.ts`
//! (the live `Agent` interface), and `packages/core/agent-loop/src/agent.ts`
//! (`ReactLoopAgent` phase machine) plus `inbox.ts` (`ReactLoopInbox` durable
//! splice semantics).
//!
//! Residual contract gaps versus the TypeScript oracle, by design:
//!
//! * Cordis fiber scoped contexts do not exist in this tree; activation is
//!   represented by the per-agent disposal flag, so `assert_active` is the
//!   faithful `fiber.assertActive()` equivalent for consumers that validate
//!   mid-operation liveness.
//! * `agent/created` / `agent/disposed` cordis event dispatch has no event
//!   plane here; lifecycle observers registered on the registry receive the
//!   same edges synchronously instead.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

use dsh_core::events::EventEnvelope;
use dsh_core::ids::{SessionId, SessionLogOffset};
use dsh_core::session_header::SessionHeader;
use dsh_core_scope::units::u041a::ScopeKey;
use dsh_core_session::units::u023a::{LiveSession, SessionEventInput, SessionRuntimeError};
use dsh_prelude::serde_json::{Value, json};
use dsh_prelude::tokio::sync::watch;
use dsh_prelude::uuid::Uuid;

use crate::cancellation::{CancelCause, CancelSource, Cancellation};
use crate::units::u031b::{AgentOptions, AgentRuntimeStatus, TurnBoundaryProjection};

/// Every failure the live Agent runtime reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentError {
    /// The agent or its owning scope was disposed (`fiber.assertActive` failure).
    InactiveContext,
    /// The session log rejected the durable mutation.
    Session(String),
    /// The inbox splice was invalid against the current pending state.
    InvalidSplice(String),
    /// Durable inbox history failed validation while composing the agent.
    InvalidInboxHistory(String),
    /// Agent options failed validation.
    InvalidOptions(String),
    /// Turn-driving or another maintenance task already owns the agent.
    Busy(String),
    /// `run_maintenance` was called outside a tokio runtime.
    NoRuntime,
    /// The id is already live in the registry.
    AlreadyRegistered(SessionId),
    /// Agent id and session id disagree.
    IdentityMismatch {
        agent: SessionId,
        session: SessionId,
    },
}

impl std::fmt::Display for AgentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InactiveContext => write!(f, "inactive context"),
            Self::Session(message) => write!(f, "{message}"),
            Self::InvalidSplice(message) => write!(f, "invalid inbox splice: {message}"),
            Self::InvalidInboxHistory(message) => write!(f, "{message}"),
            Self::InvalidOptions(message) => write!(f, "{message}"),
            Self::Busy(message) => write!(f, "{message}"),
            Self::NoRuntime => write!(f, "run_maintenance requires a tokio runtime"),
            Self::AlreadyRegistered(id) => write!(f, "agent \"{id}\" is already registered"),
            Self::IdentityMismatch { agent, session } => write!(
                f,
                "agent id \"{agent}\" does not match session id \"{session}\""
            ),
        }
    }
}

impl std::error::Error for AgentError {}

impl From<SessionRuntimeError> for AgentError {
    fn from(error: SessionRuntimeError) -> Self {
        Self::Session(error.to_string())
    }
}

/// Inbox delivery target (`next-turn` vs `next-step`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxTarget {
    NextTurn,
    NextStep,
}

impl InboxTarget {
    /// Durable event spelling (`next-turn` / `next-step`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NextTurn => "next-turn",
            Self::NextStep => "next-step",
        }
    }

    /// The target a durable event spelling names.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "next-turn" => Some(Self::NextTurn),
            "next-step" => Some(Self::NextStep),
            _ => None,
        }
    }
}

/// One identified user message exactly as it round-trips the session log.
///
/// The representation keeps the complete JSON object so the durable inbox is
/// lossless; construction validates only the identity field the splice fold
/// requires. Clones share the object: every change of an inbox copies its list.
#[derive(Debug, Clone, PartialEq)]
pub struct UserMessage(Arc<Value>);

impl UserMessage {
    /// Wrap one persisted message object. The value must be an object with a
    /// string `id`; every other field is preserved verbatim.
    pub fn from_value(value: Value) -> Result<Self, AgentError> {
        let valid = value
            .as_object()
            .and_then(|object| object.get("id"))
            .and_then(Value::as_str)
            .is_some();
        if !valid {
            return Err(AgentError::InvalidSplice(
                "inbox message must be an object with a string id".into(),
            ));
        }
        Ok(Self(Arc::new(value)))
    }

    /// Create one identified user-role text message, mirroring the oracle's
    /// `createUserMessage({ content: [{ type: 'text', text }], source: { kind } })`.
    pub fn new_text(text: &str, source_kind: &str) -> Self {
        Self(Arc::new(json!({
            "id": Uuid::new_v4().to_string(),
            "role": "user",
            "content": [{ "type": "text", "text": text }],
            "source": { "kind": source_kind },
        })))
    }

    /// Stable message identity used by splice validation.
    pub fn id(&self) -> &str {
        self.0
            .as_object()
            .and_then(|object| object.get("id"))
            .and_then(Value::as_str)
            .expect("UserMessage construction validates id")
    }

    /// The complete message object.
    pub fn as_value(&self) -> &Value {
        &self.0
    }

    /// Consume into the complete message object.
    pub fn into_value(self) -> Value {
        Arc::unwrap_or_clone(self.0)
    }
}

/// Complete pending inbox state reconstructed from durable splices.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InboxState {
    pub next_turn: Vec<UserMessage>,
    pub next_step: Vec<UserMessage>,
}

impl InboxState {
    pub fn has_pending(&self) -> bool {
        !self.next_turn.is_empty() || !self.next_step.is_empty()
    }

    fn lane(&self, target: InboxTarget) -> &Vec<UserMessage> {
        match target {
            InboxTarget::NextTurn => &self.next_turn,
            InboxTarget::NextStep => &self.next_step,
        }
    }

    fn lane_mut(&mut self, target: InboxTarget) -> &mut Vec<UserMessage> {
        match target {
            InboxTarget::NextTurn => &mut self.next_turn,
            InboxTarget::NextStep => &mut self.next_step,
        }
    }

    /// Standard splice semantics plus cross-lane id uniqueness, mirroring the
    /// oracle's inbox projection validation.
    fn splice(
        &mut self,
        target: InboxTarget,
        start: usize,
        removed_count: usize,
        inserted: Vec<UserMessage>,
    ) -> Result<Vec<UserMessage>, String> {
        let lane_len = self.lane(target).len();
        if start > lane_len || start + removed_count > lane_len {
            return Err("invalid inbox splice".into());
        }
        // Stage the mutation on a copied lane so a validation failure never
        // commits partial state, matching the oracle projection's atomic fold.
        let mut staged_lane = self.lane(target).clone();
        let removed: Vec<UserMessage> = staged_lane
            .splice(start..start + removed_count, inserted)
            .collect();
        let (next_turn, next_step) = match target {
            InboxTarget::NextTurn => (&staged_lane, &self.next_step),
            InboxTarget::NextStep => (&self.next_turn, &staged_lane),
        };
        let mut ids = std::collections::HashSet::new();
        for message in next_turn.iter().chain(next_step.iter()) {
            if !ids.insert(message.id()) {
                return Err(format!("message \"{}\" is already pending", message.id()));
            }
        }
        *self.lane_mut(target) = staged_lane;
        Ok(removed)
    }
}

/// Replay durable `agent/inbox/spliced` history into a pending state, matching
/// the oracle projection's failure semantics for invalid persisted splices.
pub fn fold_inbox_events(events: &[EventEnvelope]) -> Result<InboxState, AgentError> {
    let mut state = InboxState::default();
    for event in events {
        if event.kind != "agent/inbox/spliced" {
            continue;
        }
        let data = &event.data;
        let result = (|| -> Result<(), String> {
            let target = data
                .get("target")
                .and_then(Value::as_str)
                .and_then(InboxTarget::parse)
                .ok_or_else(|| "invalid inbox splice target".to_owned())?;
            let start = data
                .get("start")
                .and_then(Value::as_u64)
                .filter(|start| *start <= usize::MAX as u64)
                .ok_or_else(|| "invalid inbox splice".to_owned())? as usize;
            let removed_count = data
                .get("removedCount")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            let inserted = data
                .get("inserted")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|value| {
                    UserMessage::from_value(value)
                        .map_err(|_| "invalid inbox splice message".to_owned())
                })
                .collect::<Result<Vec<_>, _>>()?;
            state.splice(target, start, removed_count, inserted)?;
            Ok(())
        })();
        if let Err(error) = result {
            return Err(AgentError::InvalidInboxHistory(format!(
                "invalid persisted inbox splice at session seq {}: {}",
                event.seq.get(),
                error
            )));
        }
    }
    Ok(state)
}

/// One normalized splice committed to the session log.
#[derive(Debug, Clone, PartialEq)]
pub struct InboxSplice {
    pub target: InboxTarget,
    pub start: usize,
    pub removed_count: usize,
    pub inserted: Vec<UserMessage>,
    pub outcome_canceled: bool,
}

impl InboxSplice {
    fn event_data(&self) -> Value {
        let mut object = dsh_prelude::serde_json::Map::new();
        object.insert("target".into(), Value::String(self.target.as_str().into()));
        object.insert("start".into(), json!(self.start));
        if self.removed_count != 0 {
            object.insert("removedCount".into(), json!(self.removed_count));
        }
        object.insert(
            "inserted".into(),
            Value::Array(
                self.inserted
                    .iter()
                    .map(|message| message.as_value().clone())
                    .collect(),
            ),
        );
        if self.outcome_canceled {
            object.insert("outcome".into(), Value::String("canceled".into()));
        }
        Value::Object(object)
    }
}

/// Inbox lifecycle notification, the process-local analogue of the oracle's
/// `agent/inbox/inserted` / `claimed` / `discarded` scope-filtered emits.
#[derive(Debug, Clone, PartialEq)]
pub enum InboxNotification {
    Inserted(UserMessage),
    Claimed { message: UserMessage, turn: u64 },
    Discarded(UserMessage),
}

/// Phase of the agent's activity machine (oracle `Phase` in agent.ts).
enum Phase {
    Idle {
        last_turn: u64,
    },
    Maintenance {
        cancel: CancelSource,
        last_turn: u64,
        wake_requested: bool,
    },
    Running {
        cancel: CancelSource,
        turn: u64,
        wake_requested: bool,
    },
}

impl Phase {
    fn is_idle(&self) -> bool {
        matches!(self, Self::Idle { .. })
    }
}

struct AgentInner {
    session: LiveSession,
    scope_key: ScopeKey,
    options: RwLock<AgentOptions>,
    runtime_depth: Option<u64>,
    phase: Mutex<PhaseState>,
    inbox: Mutex<InboxState>,
    /// Held by the one splice in progress, through its notifications.
    inbox_gate: Mutex<()>,
    /// Thread holding `inbox_gate`.
    inbox_publisher: Mutex<Option<std::thread::ThreadId>>,
    claims: std::sync::atomic::AtomicU64,
    /// Claimed for a step that has not started.
    open_claim: Mutex<Vec<UserMessage>>,
    status_observers: Mutex<Vec<Box<dyn Fn(AgentRuntimeStatus) + Send + Sync>>>,
    wake_observers: Mutex<Vec<Box<dyn Fn() + Send + Sync>>>,
    inbox_observers: Mutex<Vec<Arc<dyn Fn(InboxNotification) + Send + Sync>>>,
    idle_watch: watch::Sender<bool>,
    disposed: Mutex<bool>,
    dispose_effects: Mutex<Vec<DisposeEffect>>,
}

/// Cleanup that runs once when the agent is disposed.
type DisposeEffect = Box<
    dyn FnOnce() -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> + Send,
>;

impl AgentInner {
    fn emit_wake(&self) {
        let guard = self
            .wake_observers
            .lock()
            .expect("wake observer lock poisoned");
        for observer in guard.iter() {
            observer();
        }
    }

    /// Tells [`Agent::when_idle`] whether anything is running or about to.
    /// Runs after every change of [`PhaseState`].
    fn settle(&self) {
        let guard = self.phase.lock().expect("agent phase lock poisoned");
        let idle = guard.phase.is_idle() && guard.scheduled_wakes == 0 && guard.open_drivers == 0;
        let idle = idle || *self.disposed.lock().expect("agent disposal lock poisoned");
        self.idle_watch.send_if_modified(|known| std::mem::replace(known, idle) != idle);
    }
}

struct PhaseState {
    phase: Phase,
    scheduled_wakes: usize,
    open_drivers: usize,
}

/// Covers the gap between a waking submission and the driver's phase claim.
/// Drop also releases the reservation if the scheduled task is discarded.
pub struct ScheduledWake(Arc<AgentInner>);

impl Drop for ScheduledWake {
    fn drop(&mut self) {
        self.0.phase.lock().expect("agent phase lock poisoned").scheduled_wakes -= 1;
        self.0.settle();
    }
}

/// Covers a driver until it has decided about input that came while its last
/// turn ended, so that [`Agent::when_idle`] does not resolve in between.
pub struct OpenDriver(Arc<AgentInner>);

impl Drop for OpenDriver {
    fn drop(&mut self) {
        self.0.phase.lock().expect("agent phase lock poisoned").open_drivers -= 1;
        self.0.settle();
    }
}

/// One claim of an agent's idle phase, from [`Agent::begin_maintenance`].
/// Dropping it returns the agent to idle and replays a wake that arrived
/// meanwhile.
pub struct Maintenance {
    inner: Arc<AgentInner>,
    signal: Cancellation,
}

impl Maintenance {
    /// The signal `Agent::cancel` aborts.
    pub fn signal(&self) -> Cancellation {
        self.signal.clone()
    }
}

impl Drop for Maintenance {
    fn drop(&mut self) {
        let wake = {
            let mut guard = self.inner.phase.lock().expect("agent phase lock poisoned");
            let Phase::Maintenance {
                cancel,
                last_turn,
                wake_requested,
            } = &guard.phase
            else {
                return;
            };
            let wake = *wake_requested && cancel.cause() != Some(CancelCause::Disposed);
            let last_turn = *last_turn;
            guard.phase = Phase::Idle { last_turn };
            wake && !*self
                .inner
                .disposed
                .lock()
                .expect("agent disposal lock poisoned")
        };
        if wake
            && self
                .inner
                .inbox
                .lock()
                .expect("inbox poisoned")
                .has_pending()
        {
            self.inner.emit_wake();
        }
        self.inner.settle();
    }
}

/// Exclusive right to change one agent's inbox, released on drop.
struct InboxPublication<'a> {
    publisher: &'a Mutex<Option<std::thread::ThreadId>>,
    _gate: std::sync::MutexGuard<'a, ()>,
}

impl Drop for InboxPublication<'_> {
    fn drop(&mut self) {
        *self
            .publisher
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
}

fn normalize_splice_start(start: f64, lane_len: usize) -> usize {
    let truncated = start.trunc();
    let resolved = if truncated.is_nan() {
        0.0
    } else if truncated < 0.0 {
        (lane_len as f64 + truncated).max(0.0)
    } else {
        truncated.min(lane_len as f64)
    };
    resolved as usize
}

fn normalize_splice_delete_count(delete_count: f64, available: usize) -> usize {
    let truncated = delete_count.trunc();
    let resolved = if truncated.is_nan() {
        0.0
    } else {
        truncated.max(0.0).min(available as f64)
    };
    resolved as usize
}

/// The identity-bearing live Agent object.
///
/// Identity is object identity: consumers hold `Arc<Agent>` and the registry
/// returns the same `Arc` allocation on every lookup of one live agent, so
/// `Arc::ptr_eq` is the equality test the oracle's `===` expresses.
///
/// The session log is the durable source of truth: inbox mutations are
/// validated against the live fold, committed through `Session.append`, and
/// applied to the fold only after the commit succeeds — the same ordering the
/// oracle's session-projection registry guarantees.
pub struct Agent {
    inner: Arc<AgentInner>,
}

impl std::fmt::Debug for Agent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Agent")
            .field("id", &self.id())
            .field("status", &self.status())
            .finish()
    }
}

impl Agent {
    /// Compose a live agent over an already-materialized session. Durable
    /// inbox history is folded and validated before the object exists, which
    /// is the cold-session activation path: a resumed session reconstructs
    /// pending input exactly where it left off or fails loudly.
    pub fn compose(session: LiveSession, options: AgentOptions) -> Result<Arc<Self>, AgentError> {
        Self::compose_with_scope(session, options, ScopeKey::new())
    }

    /// Compose with an explicit execution-scope key. The scope key is the
    /// process-local execution-scope identity oracle consumers read through
    /// the agent's scoped context.
    pub fn compose_with_scope(
        session: LiveSession,
        options: AgentOptions,
        scope_key: ScopeKey,
    ) -> Result<Arc<Self>, AgentError> {
        options.validate().map_err(AgentError::InvalidOptions)?;
        let inbox = fold_inbox_events(&session.events())?;
        let last_turn = TurnBoundaryProjection::from_events(&session.events()).last_turn;
        let (idle_watch, _) = watch::channel(true);
        Ok(Arc::new(Self {
            inner: Arc::new(AgentInner {
                session,
                scope_key,
                options: RwLock::new(options),
                runtime_depth: None,
                phase: Mutex::new(PhaseState {
                    phase: Phase::Idle { last_turn },
                    scheduled_wakes: 0,
                    open_drivers: 0,
                }),
                inbox: Mutex::new(inbox),
                inbox_gate: Mutex::new(()),
                inbox_publisher: Mutex::new(None),
                claims: Default::default(),
                open_claim: Default::default(),
                status_observers: Mutex::new(Vec::new()),
                wake_observers: Mutex::new(Vec::new()),
                inbox_observers: Mutex::new(Vec::new()),
                idle_watch,
                disposed: Mutex::new(false),
                dispose_effects: Mutex::new(Vec::new()),
            }),
        }))
    }

    /// `subagentDepth` is a runtime option, never written into a Session header.
    pub fn compose_with_depth(
        session: LiveSession,
        options: AgentOptions,
        depth: Option<u64>,
    ) -> Result<Arc<Self>, AgentError> {
        if depth.is_some_and(|value| value > dsh_core::ids::MAX_SAFE_INTEGER) {
            return Err(AgentError::InvalidOptions("invalid subagentDepth".into()));
        }
        let mut agent = Self::compose(session, options)?;
        let fresh = Arc::get_mut(&mut agent).expect("unpublished agent");
        Arc::get_mut(&mut fresh.inner).expect("unpublished agent state").runtime_depth = depth;
        Ok(agent)
    }

    pub fn runtime_depth(&self) -> Option<u64> {
        self.inner.runtime_depth
    }

    /// A supplied depth can consume more of the delegation budget, never less.
    pub fn delegation_depth(&self) -> u64 {
        self.header().delegation_depth.unwrap_or_default().max(self.runtime_depth().unwrap_or_default())
    }

    /// Session-backed agent identity; equals `session().id()` by construction.
    pub fn id(&self) -> SessionId {
        self.inner.session.id()
    }

    /// The live session this agent drives; its log is the durable source of truth.
    pub fn session(&self) -> LiveSession {
        self.inner.session.clone()
    }

    /// Exact immutable execution-scope identity.
    pub fn scope_key(&self) -> ScopeKey {
        self.inner.scope_key
    }

    /// Whether the session header records subagent origin.
    pub fn is_subagent(&self) -> bool {
        self.inner.session.header().origin
            == Some(dsh_core::session_header::SessionOrigin::Subagent)
    }

    /// Whether the Session was created or copied for this agent, not opened
    /// from storage.
    pub fn is_new(&self) -> bool {
        self.inner.session.first_lifecycle_seq() as u64 == self.inner.session.inherited_event_count().get()
    }

    /// The immutable session header snapshot.
    pub fn header(&self) -> SessionHeader {
        self.inner.session.header()
    }

    /// The durable event log in append order.
    pub fn events(&self) -> Vec<EventEnvelope> {
        self.inner.session.events()
    }

    /// Number of events in the durable log.
    pub fn event_count(&self) -> usize {
        self.inner.session.len()
    }

    /// The event at the zero-based `index`, or `None` past the end of the log.
    pub fn event_at(&self, index: usize) -> Option<EventEnvelope> {
        self.inner.session.event_at(index)
    }

    /// The events from the zero-based `offset` through the end of the log.
    pub fn events_from(&self, offset: usize) -> Vec<EventEnvelope> {
        self.inner.session.events_from(offset, usize::MAX)
    }

    /// Exact fork-inherited prefix length, when the session is a seeded fork.
    pub fn inherited_event_count(&self) -> SessionLogOffset {
        self.inner.session.inherited_event_count()
    }

    /// Commit one durable event through the session's own validation. The
    /// agent identity does not weaken the session append contract. Surface
    /// events (`user/message` and the other message-producing types) require
    /// [`Agent::append_surface_event`] — the session rejects them here exactly
    /// as the oracle does.
    pub fn append_event(&self, kind: &str, data: Value) -> Result<EventEnvelope, AgentError> {
        self.append_event_inner(kind, data, None, None)
    }

    /// Commit one durable surface event with its exact surface intent, the
    /// `surfaceOp`/`sourceEventSeqs` metadata the oracle requires for every
    /// message-producing event.
    pub fn append_surface_event(
        &self,
        kind: &str,
        data: Value,
        surface_op: Value,
        source_event_seqs: Option<Value>,
    ) -> Result<EventEnvelope, AgentError> {
        self.append_event_inner(kind, data, Some(surface_op), source_event_seqs)
    }

    fn append_event_inner(
        &self,
        kind: &str,
        data: Value,
        surface_op: Option<Value>,
        source_event_seqs: Option<Value>,
    ) -> Result<EventEnvelope, AgentError> {
        Ok(self.inner.session.append(SessionEventInput {
            kind: kind.to_owned(),
            data,
            surface_op,
            source_event_seqs,
            ignorable: None,
            time: None,
        })?)
    }

    /// `agent.session.requestHeader()?.config` — the folded latest canonical
    /// request header, when any request has been recorded.
    pub fn request_header(&self) -> Option<Value> {
        self.inner
            .session
            .request_header()
            .ok()
            .flatten()
            .and_then(|header| dsh_prelude::serde_json::to_value(header).ok())
    }

    /// The `config` member of the folded request header, when present.
    pub fn request_header_config(&self) -> Option<Value> {
        self.request_header()
            .and_then(|header| header.get("config").cloned())
    }

    /// Route fallback and output controls. Live until the session records a
    /// selection or request; step preparation captures their value.
    pub fn options(&self) -> AgentOptions {
        self.inner
            .options
            .read()
            .expect("agent options lock poisoned")
            .clone()
    }

    /// Replace the live route fallback options. Validation failures reject
    /// without mutating.
    pub fn set_options(&self, options: AgentOptions) -> Result<(), AgentError> {
        options.validate().map_err(AgentError::InvalidOptions)?;
        *self
            .inner
            .options
            .write()
            .expect("agent options lock poisoned") = options;
        Ok(())
    }

    /// Turn and step positions recorded in the session.
    pub fn turn_boundary(&self) -> TurnBoundaryProjection {
        TurnBoundaryProjection::from_events(&self.inner.session.events())
    }

    fn model_selection_projection(&self) -> crate::units::u031b::ModelSelectionProjectionState {
        let mut projection = crate::units::u031b::ModelSelectionProjectionState::default();
        self.inner.session.read_events(|events| events.iter().for_each(|event| projection.apply(event)));
        projection
    }

    /// `agent.model.current()` — the detached model choice for the next step:
    /// recorded pending selection, then the last recorded request, then the
    /// live options route fallback.
    pub fn model_current(&self) -> Option<crate::units::u031b::ModelSelection> {
        self.model_selection_projection().current(&self.options())
    }

    /// Whether `agent.model.select()` must append a durable record. Equality
    /// with an options-only fallback does not suppress the record; equality
    /// with a recorded pending/last-used selection does, exactly as the oracle.
    pub fn model_selection_record_needed(
        &self,
        selection: &crate::units::u031b::ModelSelection,
    ) -> bool {
        self.model_selection_projection()
            .selection_record_needed(selection)
    }

    /// Use `selection` from the next step on, written down unless it already is.
    pub fn select_model(
        &self,
        selection: &crate::units::u031b::ModelSelection,
    ) -> Result<(), AgentError> {
        if !self.model_selection_record_needed(selection) {
            return Ok(());
        }
        let mut data = json!({ "provider": selection.provider, "model": selection.model });
        if let Some(effort) = &selection.reasoning_effort {
            data["reasoningEffort"] = json!(effort);
        }
        self.append_event("model/selection", data).map(drop)
    }

    /// The current lifecycle state: `running` while turn-driving owns the
    /// agent, `idle` otherwise (maintenance does not publish `running`).
    pub fn status(&self) -> AgentRuntimeStatus {
        let guard = self.inner.phase.lock().expect("agent phase lock poisoned");
        match &guard.phase {
            Phase::Running { .. } => AgentRuntimeStatus::Running,
            Phase::Idle { .. } | Phase::Maintenance { .. } => AgentRuntimeStatus::Idle,
        }
    }

    /// Whether nothing owns the agent: no turn and no maintenance such as
    /// compaction. [`Self::status`] reports maintenance as idle.
    pub fn is_settled(&self) -> bool {
        let guard = self.inner.phase.lock().expect("agent phase lock poisoned");
        matches!(guard.phase, Phase::Idle { .. })
    }

    /// The turn number of the running driver phase, when one owns the agent.
    pub fn active_turn(&self) -> Option<u64> {
        let guard = self.inner.phase.lock().expect("agent phase lock poisoned");
        match &guard.phase {
            Phase::Running { turn, .. } => Some(*turn),
            _ => None,
        }
    }

    /// Complete pending inbox state.
    pub fn inbox_state(&self) -> InboxState {
        self.inner
            .inbox
            .lock()
            .expect("agent inbox lock poisoned")
            .clone()
    }

    /// How many times a step has finished claiming its input.
    pub fn claims(&self) -> u64 {
        self.inner.claims.load(std::sync::atomic::Ordering::Acquire)
    }

    /// Whether the agent's owning scope has been disposed.
    pub fn is_disposed(&self) -> bool {
        *self
            .inner
            .disposed
            .lock()
            .expect("agent disposal lock poisoned")
    }

    /// `fiber.assertActive` equivalent: rejects mid-operation work when the
    /// agent's scope was disposed. The error spelling matches the cordis
    /// fiber inactivity failure.
    pub fn assert_active(&self) -> Result<(), AgentError> {
        if self.is_disposed() {
            return Err(AgentError::InactiveContext);
        }
        Ok(())
    }

    /// Subscribe to status transitions. Observers are invoked synchronously
    /// after each transition commits, mirroring the `agent/status` emit mode.
    pub fn observe_status(&self, observer: impl Fn(AgentRuntimeStatus) + Send + Sync + 'static) {
        self.inner
            .status_observers
            .lock()
            .expect("status observer lock poisoned")
            .push(Box::new(observer));
    }

    /// Subscribe to driver wake requests. Notifications fire after the waking
    /// splice commits; the production composer consumes them through this seam.
    pub fn observe_wake(&self, observer: impl Fn() + Send + Sync + 'static) {
        self.inner
            .wake_observers
            .lock()
            .expect("wake observer lock poisoned")
            .push(Box::new(observer));
    }

    /// Subscribe to inbox lifecycle notifications.
    pub fn observe_inbox(&self, observer: impl Fn(InboxNotification) + Send + Sync + 'static) {
        self.inner
            .inbox_observers
            .lock()
            .expect("inbox observer lock poisoned")
            .push(Arc::new(observer));
    }

    /// Apply standard splice semantics and durably record the normalized
    /// result, exactly the oracle `Inbox.splice` contract: validation happens
    /// against the live fold, the commit goes through `Session.append`, and
    /// the fold mutates only after a successful commit. Returns the removed
    /// messages.
    ///
    /// This unsigned convenience accepts the coordinates Rust callers already
    /// hold. Use [`Agent::splice_inbox_numeric`] when porting a caller whose
    /// coordinates use the oracle's JavaScript number domain (negative,
    /// fractional, NaN, or infinite values).
    pub fn splice_inbox(
        &self,
        target: InboxTarget,
        start: usize,
        removed_count: usize,
        inserted: Vec<UserMessage>,
    ) -> Result<Vec<UserMessage>, AgentError> {
        self.splice_inbox_numeric(target, start as f64, removed_count as f64, inserted)
    }

    /// Oracle-exact numeric splice coordinates: truncate toward zero, resolve
    /// negative starts from the lane end, clamp both coordinates into range,
    /// treat NaN as zero, and do not commit a no-op mutation.
    pub fn splice_inbox_numeric(
        &self,
        target: InboxTarget,
        start: f64,
        removed_count: f64,
        inserted: Vec<UserMessage>,
    ) -> Result<Vec<UserMessage>, AgentError> {
        self.splice_inbox_inner(target, start, removed_count, inserted, true)
    }

    /// Replace one pending message in place by identity, searching next-turn
    /// before next-step exactly as the oracle does. Returns `false` when the
    /// identity is no longer pending; duplicate identities introduced by the
    /// replacement remain validation errors.
    pub fn replace_inbox_message(
        &self,
        message_id: &str,
        replacement: UserMessage,
    ) -> Result<bool, AgentError> {
        self.splice_inbox_at_message(message_id, vec![replacement])
    }

    /// Remove one pending message by identity. The durable splice carries the
    /// oracle's cancellation outcome because user-visible removal withdraws
    /// queued work.
    pub fn remove_inbox_message(&self, message_id: &str) -> Result<bool, AgentError> {
        self.splice_inbox_at_message(message_id, Vec::new())
    }

    /// Replace the pending message `message_id` with `inserted`. Returns
    /// `false` when the identity is no longer pending.
    fn splice_inbox_at_message(
        &self,
        message_id: &str,
        inserted: Vec<UserMessage>,
    ) -> Result<bool, AgentError> {
        if self.locate_inbox_message(message_id).is_none() {
            return Ok(false);
        }
        let _publication = self.begin_inbox_publication()?;
        let Some((target, index)) = self.locate_inbox_message(message_id) else {
            return Ok(false);
        };
        self.commit_inbox_splice(target, index, 1, inserted, true)?;
        Ok(true)
    }

    fn locate_inbox_message(&self, message_id: &str) -> Option<(InboxTarget, usize)> {
        let state = self.inbox_state();
        for target in [InboxTarget::NextTurn, InboxTarget::NextStep] {
            let position = state
                .lane(target)
                .iter()
                .position(|message| message.id() == message_id);
            if let Some(index) = position {
                return Some((target, index));
            }
        }
        None
    }

    fn splice_inbox_inner(
        &self,
        target: InboxTarget,
        start: f64,
        removed_count: f64,
        inserted: Vec<UserMessage>,
        outcome_canceled: bool,
    ) -> Result<Vec<UserMessage>, AgentError> {
        let resolve = || {
            let lane_len = self.inbox_state().lane(target).len();
            let start = normalize_splice_start(start, lane_len);
            (start, normalize_splice_delete_count(removed_count, lane_len - start))
        };
        if inserted.is_empty() && resolve().1 == 0 {
            return Ok(Vec::new());
        }
        // Coordinates resolve against the state this splice commits to.
        let _publication = self.begin_inbox_publication()?;
        let (start, removed_count) = resolve();
        if removed_count == 0 && inserted.is_empty() {
            return Ok(Vec::new());
        }
        self.commit_inbox_splice(
            target,
            start,
            removed_count,
            inserted,
            outcome_canceled && removed_count != 0,
        )
    }

    /// Reserve the inbox for one splice and its notifications. Other threads
    /// wait; an observer cannot splice from its publishing thread, matching
    /// [`SessionRuntimeError::ReentrantAppend`].
    fn begin_inbox_publication(&self) -> Result<InboxPublication<'_>, AgentError> {
        let caller = std::thread::current().id();
        let publisher = *self
            .inner
            .inbox_publisher
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // A Session observer holds the append lock that a splice in progress
        // on another thread may be waiting for, and its own append would be
        // refused, so it must not wait here.
        if publisher == Some(caller) || self.inner.session.is_publishing_here() {
            return Err(AgentError::Session(
                "reentrant inbox splice during observer publication".into(),
            ));
        }
        // The gate guards no data, so a panicking observer leaves it usable.
        let gate = self
            .inner
            .inbox_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *self
            .inner
            .inbox_publisher
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(caller);
        Ok(InboxPublication {
            publisher: &self.inner.inbox_publisher,
            _gate: gate,
        })
    }

    /// Commit one resolved splice and publish it. The caller holds the
    /// [`InboxPublication`], so the state cannot change in between.
    fn commit_inbox_splice(
        &self,
        target: InboxTarget,
        start: usize,
        removed_count: usize,
        inserted: Vec<UserMessage>,
        outcome_canceled: bool,
    ) -> Result<Vec<UserMessage>, AgentError> {
        // Validate against a clone so a failed commit leaves the live fold
        // untouched; the oracle validates inside the projection fold.
        let mut staged = self.inbox_state();
        let removed = staged
            .splice(target, start, removed_count, inserted.clone())
            .map_err(AgentError::InvalidSplice)?;
        let splice = InboxSplice {
            target,
            start,
            removed_count,
            inserted: inserted.clone(),
            outcome_canceled,
        };
        self.inner.session.append(SessionEventInput {
            kind: "agent/inbox/spliced".into(),
            data: splice.event_data(),
            surface_op: None,
            source_event_seqs: None,
            ignorable: None,
            time: None,
        })?;
        *self.inner.inbox.lock().expect("agent inbox lock poisoned") = staged;
        let mut notifications = Vec::new();
        if outcome_canceled {
            notifications.extend(removed.iter().cloned().map(InboxNotification::Discarded));
        }
        notifications.extend(inserted.into_iter().map(InboxNotification::Inserted));
        self.emit_inbox(notifications);
        Ok(removed)
    }

    fn emit_inbox(&self, notifications: Vec<InboxNotification>) {
        if notifications.is_empty() {
            return;
        }
        // Observers run without this lock: one may wait for another thread's
        // splice, which notifies them too.
        let observers = self
            .inner
            .inbox_observers
            .lock()
            .expect("inbox observer lock poisoned")
            .clone();
        for notification in notifications {
            for observer in &observers {
                observer(notification.clone());
            }
        }
    }

    /// Durably cancel all pending input, clearing next-step before next-turn.
    /// Mirrors oracle `Inbox.clear()`.
    pub fn clear_inbox(&self) -> Result<(), AgentError> {
        self.settle_claim();
        for target in [InboxTarget::NextStep, InboxTarget::NextTurn] {
            self.splice_inbox_inner(target, 0.0, f64::INFINITY, Vec::new(), true)?;
        }
        Ok(())
    }

    /// Append one message to a pending list.
    pub fn inbox_append(
        &self,
        target: InboxTarget,
        message: UserMessage,
    ) -> Result<(), AgentError> {
        self.splice_inbox_numeric(target, f64::INFINITY, 0.0, vec![message])?;
        Ok(())
    }

    /// Prepend one message to a pending list.
    pub fn inbox_prepend(
        &self,
        target: InboxTarget,
        message: UserMessage,
    ) -> Result<(), AgentError> {
        self.splice_inbox(target, 0, 0, vec![message])?;
        Ok(())
    }

    /// Remove and return the complete batch proposed for one step, mirroring
    /// oracle `Inbox.claim`: next-step input first, then at most one queued
    /// turn when the boundary consumes turns.
    pub fn claim_inbox(
        &self,
        target: InboxTarget,
        turn: u64,
    ) -> Result<Vec<UserMessage>, AgentError> {
        let mut claimed = self.splice_inbox_inner(
            InboxTarget::NextStep,
            0.0,
            f64::INFINITY,
            Vec::new(),
            false,
        )?;
        if target == InboxTarget::NextTurn {
            claimed.extend(self.splice_inbox_inner(
                InboxTarget::NextTurn,
                0.0,
                1.0,
                Vec::new(),
                false,
            )?);
        }
        self.inner
            .open_claim
            .lock()
            .expect("open claim lock poisoned")
            .extend(claimed.iter().cloned());
        self.emit_inbox(
            claimed
                .iter()
                .cloned()
                .map(|message| InboxNotification::Claimed { message, turn })
                .collect(),
        );
        self.inner.claims.fetch_add(1, std::sync::atomic::Ordering::Release);
        Ok(claimed)
    }

    /// The claimed messages belong to a step now, or to nobody.
    pub fn settle_claim(&self) {
        self.inner.open_claim.lock().expect("open claim lock poisoned").clear();
    }

    /// Put messages claimed for a step that never started back at the head of
    /// the next turn, unless the queue was cleared since. Mirrors oracle
    /// `Inbox.returnClaims()`.
    pub fn return_claim(&self) -> Result<(), AgentError> {
        let mut claimed =
            std::mem::take(&mut *self.inner.open_claim.lock().expect("open claim lock poisoned"));
        let queued = self.inbox_state();
        claimed.retain(|message| {
            !queued.next_step.iter().chain(&queued.next_turn).any(|other| other.id() == message.id())
        });
        if !claimed.is_empty() {
            self.splice_inbox(InboxTarget::NextTurn, 0, 0, claimed)?;
        }
        Ok(())
    }

    /// Route identified input to an inbox boundary and optionally wake the
    /// driver, mirroring oracle `Agent.send`. Waking input submitted after
    /// active cancellation is reclassified to the next-turn lane. The wake
    /// itself is delivered to wake observers after the splice commits.
    pub fn send(
        &self,
        message: UserMessage,
        target: InboxTarget,
        wakeup: bool,
    ) -> Result<(), AgentError> {
        let waking_after_abort = wakeup && {
            let guard = self.inner.phase.lock().expect("agent phase lock poisoned");
            match &guard.phase {
                Phase::Idle { .. } => false,
                Phase::Maintenance { cancel, .. } | Phase::Running { cancel, .. } => {
                    cancel.is_cancelled()
                }
            }
        };
        let resolved = if waking_after_abort {
            InboxTarget::NextTurn
        } else {
            target
        };
        self.inbox_append(resolved, message)?;
        if wakeup {
            if waking_after_abort {
                let mut guard = self.inner.phase.lock().expect("agent phase lock poisoned");
                match &mut guard.phase {
                    Phase::Maintenance { wake_requested, .. }
                    | Phase::Running { wake_requested, .. } => *wake_requested = true,
                    Phase::Idle { .. } => {}
                }
            }
            self.emit_wake();
        }
        Ok(())
    }

    /// Start what waits in the inbox, without adding to it: after a stopped or
    /// failed turn it stays there until somebody asks. Nothing happens with an
    /// empty inbox, and no second turn starts beside a running one.
    pub fn wake(&self) {
        if self.is_disposed() || !self.inbox_state().has_pending() {
            return;
        }
        {
            let mut guard = self.inner.phase.lock().expect("agent phase lock poisoned");
            let state = &mut *guard;
            match &mut state.phase {
                Phase::Running {
                    cancel,
                    wake_requested,
                    ..
                } => {
                    // A stopped turn that is still ending takes the wake then.
                    *wake_requested |= cancel.is_cancelled();
                    return;
                }
                Phase::Idle { .. } if state.scheduled_wakes != 0 => return,
                _ => {}
            }
        }
        self.emit_wake();
    }

    fn emit_wake(&self) {
        if let Phase::Maintenance {
            cancel,
            wake_requested,
            ..
        } = &mut self
            .inner
            .phase
            .lock()
            .expect("agent phase lock poisoned")
            .phase
        {
            // Settlement replays the wake.
            *wake_requested |= cancel.cause() != Some(CancelCause::Disposed);
            return;
        }
        self.inner.emit_wake();
    }

    /// Queue an ordinary follow-up turn and wake the driver.
    pub fn followup(&self, message: UserMessage) -> Result<(), AgentError> {
        self.send(message, InboxTarget::NextTurn, true)
    }

    /// Submit steering for the nearest step.
    pub fn steer(&self, message: UserMessage) -> Result<(), AgentError> {
        self.send(message, InboxTarget::NextStep, true)
    }

    /// Queue model-facing context for the next pre-step without waking.
    pub fn inject(&self, message: UserMessage) -> Result<(), AgentError> {
        self.send(message, InboxTarget::NextStep, false)
    }

    /// `agent.inject(createUserMessage({ content: [{ type: 'text', text }],
    /// source: { kind } }))` as one call — the exact shape working-directory
    /// and similar producers queue.
    pub fn inject_user_message(&self, text: &str, source_kind: &str) -> Result<(), AgentError> {
        self.inject(UserMessage::new_text(text, source_kind))
    }

    /// Clear queued and steering work — unless `keep_inbox` — and abort the
    /// active turn or between-turn task. First cause wins. Queue-write
    /// failures still abort the activity and propagate to the caller.
    pub fn cancel(&self, cause: CancelCause, keep_inbox: bool) -> Result<(), AgentError> {
        let mut result = Ok(());
        if !keep_inbox {
            result = self.clear_inbox();
        }
        let mut guard = self.inner.phase.lock().expect("agent phase lock poisoned");
        match &mut guard.phase {
            Phase::Idle { .. } => {}
            Phase::Maintenance {
                cancel,
                wake_requested,
                ..
            }
            | Phase::Running {
                cancel,
                wake_requested,
                ..
            } => {
                if !keep_inbox {
                    *wake_requested = false;
                }
                cancel.cancel(cause);
            }
        }
        result
    }

    /// Resolve after the current whole-agent activity reaches quiescence.
    pub async fn when_idle(&self) {
        let mut receiver = self.inner.idle_watch.subscribe();
        let _ = receiver.wait_for(|idle| *idle).await;
    }

    /// A driver wake is either already owned by maintenance (replayed when it
    /// settles) or reserved synchronously before the scheduler yields. Merely
    /// injecting non-waking context does not prevent idle maintenance.
    pub fn reserve_driver_wake(&self) -> Option<ScheduledWake> {
        let mut guard = self.inner.phase.lock().expect("agent phase lock poisoned");
        if self.is_disposed() {
            return None;
        }
        if let Phase::Maintenance { wake_requested, cancel, .. } = &mut guard.phase {
            *wake_requested |= cancel.cause() != Some(CancelCause::Disposed);
            return None;
        }
        guard.scheduled_wakes += 1;
        drop(guard);
        self.inner.settle();
        Some(ScheduledWake(self.inner.clone()))
    }

    /// Held by a driver from its wake to its last decision.
    pub fn open_driver(&self) -> OpenDriver {
        self.inner.phase.lock().expect("agent phase lock poisoned").open_drivers += 1;
        self.inner.settle();
        OpenDriver(self.inner.clone())
    }

    /// Whether a turn runs or a wake has reserved the next one. The oracle's
    /// `Agent.status` is `running` from the wake on.
    pub fn is_driven(&self) -> bool {
        let guard = self.inner.phase.lock().expect("agent phase lock poisoned");
        match guard.phase {
            Phase::Running { .. } => true,
            Phase::Idle { .. } => guard.scheduled_wakes != 0,
            Phase::Maintenance { .. } => false,
        }
    }

    /// Claim the idle phase for work outside a turn. Waking input stays in the
    /// inbox until the returned value drops, which wakes the driver for it;
    /// public status stays `idle`. Fails while a turn or other maintenance
    /// owns the agent.
    pub fn begin_maintenance(&self) -> Result<Maintenance, AgentError> {
        let (cancel, signal) = CancelSource::new();
        let mut guard = self.inner.phase.lock().expect("agent phase lock poisoned");
        if guard.scheduled_wakes != 0 || self.is_disposed() {
            return Err(AgentError::Busy(format!("agent \"{}\" is not available for maintenance", self.id())));
        }
        let Phase::Idle { last_turn } = guard.phase else {
            return Err(AgentError::Busy(format!(
                "agent \"{}\" already has active work",
                self.id()
            )));
        };
        guard.phase = Phase::Maintenance {
            cancel,
            last_turn,
            wake_requested: false,
        };
        drop(guard);
        self.inner.settle();
        Ok(Maintenance {
            inner: self.inner.clone(),
            signal,
        })
    }

    /// Run one task under [`Self::begin_maintenance`], on the current tokio
    /// runtime. The task receives a signal aborted by `cancel`.
    pub async fn run_maintenance<T, F, Fut>(&self, task: F) -> Result<T, AgentError>
    where
        F: FnOnce(Cancellation) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = T> + Send + 'static,
        T: Send + 'static,
    {
        let runtime = dsh_prelude::tokio::runtime::Handle::try_current()
            .map_err(|_| AgentError::NoRuntime)?;
        let maintenance = self.begin_maintenance()?;
        runtime
            .spawn(async move { task(maintenance.signal()).await })
            .await
            .map_err(|_| AgentError::Session("maintenance task worker stopped".into()))
    }

    /// Mark the agent running under a driver. This is the seam the future
    /// agent-loop integration uses; it is public because the driver lives in
    /// another crate. Returns an error when the agent is not idle.
    pub fn begin_driver_turn(&self, turn: u64) -> Result<Cancellation, AgentError> {
        let (cancel, signal) = CancelSource::new();
        let mut guard = self.inner.phase.lock().expect("agent phase lock poisoned");
        if !guard.phase.is_idle() {
            return Err(AgentError::Busy(format!(
                "agent \"{}\" already has active work",
                self.id()
            )));
        }
        guard.phase = Phase::Running {
            cancel,
            turn,
            wake_requested: false,
        };
        drop(guard);
        self.inner.settle();
        self.publish_status();
        Ok(signal)
    }

    /// Renew cancellation ownership for the next turn inside one continuous
    /// running driver phase. This mirrors the oracle replacing
    /// `phase.abort` without publishing idle while its live driver drains a
    /// queued tail. `carry_cause` is true only when the prior turn completed
    /// without consuming cancellation; it preserves a cancellation that raced
    /// the inter-turn boundary instead of attributing it to that completed
    /// turn. A turn that already settled as aborted consumed its cause and
    /// therefore renews with `carry_cause: false`.
    ///
    /// No cache or queue is retained here: the replaced `CancelSource` is
    /// dropped when this frame returns, while previously issued receiver
    /// clones remain owned by their settled turn.
    pub fn renew_driver_turn(
        &self,
        turn: u64,
        carry_cause: bool,
    ) -> Result<Cancellation, AgentError> {
        let (replacement, signal) = CancelSource::new();
        let mut guard = self.inner.phase.lock().expect("agent phase lock poisoned");
        match &mut guard.phase {
            Phase::Running {
                cancel,
                turn: active_turn,
                wake_requested,
            } => {
                if carry_cause && let Some(cause) = cancel.cause() {
                    replacement.cancel(cause);
                }
                *cancel = replacement;
                *active_turn = turn;
                *wake_requested = false;
                Ok(signal)
            }
            Phase::Idle { .. } | Phase::Maintenance { .. } => Err(AgentError::Busy(format!(
                "agent \"{}\" has no running driver turn to renew",
                self.id()
            ))),
        }
    }

    /// Release a running phase back to idle after the driver retires.
    /// `last_turn` is the last committed turn number.
    pub fn end_driver_turn(&self, last_turn: u64) {
        let wake_requested = {
            let mut guard = self.inner.phase.lock().expect("agent phase lock poisoned");
            let requested = match &guard.phase {
                Phase::Running { wake_requested, .. } => *wake_requested,
                _ => false,
            };
            guard.phase = Phase::Idle { last_turn };
            requested
        };
        self.publish_status();
        if wake_requested && self.inbox_state().has_pending() {
            self.emit_wake();
        }
        self.inner.settle();
    }

    fn publish_status(&self) {
        let status = self.status();
        let guard = self
            .inner
            .status_observers
            .lock()
            .expect("status observer lock poisoned");
        for observer in guard.iter() {
            observer(status);
        }
    }

    /// Register cleanup for agent disposal, the counterpart of the oracle's
    /// `agent.ctx.effect`. The cleanup runs on the current Tokio runtime after
    /// `dispose` aborts active work; it runs at once when the agent is already
    /// disposed. Returns `false` and drops the cleanup when no runtime is
    /// available to run it.
    pub fn effect<F, Fut>(&self, cleanup: F) -> bool
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        let effect: DisposeEffect = Box::new(move || Box::pin(cleanup()));
        if !self.is_disposed() {
            let mut effects = self
                .inner
                .dispose_effects
                .lock()
                .expect("agent dispose effects poisoned");
            // Re-check under the lock: `dispose` drains while holding it.
            if !*self.inner.disposed.lock().expect("agent disposal lock poisoned") {
                effects.push(effect);
                return true;
            }
            drop(effects);
            return Self::spawn_effect(effect);
        }
        Self::spawn_effect(effect)
    }

    fn spawn_effect(effect: DisposeEffect) -> bool {
        match dsh_prelude::tokio::runtime::Handle::try_current() {
            Ok(handle) => {
                handle.spawn(effect());
                true
            }
            Err(_) => false,
        }
    }

    /// Dispose the agent's scope: abort active work with the `disposed`
    /// cause, mark the scope inactive, and leave the durable log untouched.
    /// Idempotent; registry removal is the registry's own concern.
    pub fn dispose(&self) {
        {
            let mut disposed = self
                .inner
                .disposed
                .lock()
                .expect("agent disposal lock poisoned");
            if *disposed {
                return;
            }
            *disposed = true;
        }
        let _ = self.cancel(CancelCause::Disposed, false);
        self.inner.settle();
        let effects = std::mem::take(
            &mut *self
                .inner
                .dispose_effects
                .lock()
                .expect("agent dispose effects poisoned"),
        );
        // Newest first, like Cordis effect unwinding.
        for effect in effects.into_iter().rev() {
            Self::spawn_effect(effect);
        }
    }
}

/// Lifecycle edge published by the registry, the process-local analogue of
/// the oracle's serial `agent/created` and emit `agent/disposed` dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentLifecycleEdge {
    Created,
    Disposed,
}

type LifecycleObserver = Arc<dyn Fn(&Arc<Agent>, AgentLifecycleEdge) + Send + Sync>;
type SetupObserver = Arc<dyn Fn(&Arc<Agent>) + Send + Sync>;

/// The live-agent registry (`ctx.agents`). Object identity is the contract:
/// repeated `get` of one live agent returns clones of one `Arc` allocation,
/// so `Arc::ptr_eq` is faithful oracle `===` semantics.
#[derive(Clone, Default)]
pub struct LiveAgentRegistry {
    agents: Arc<RwLock<HashMap<SessionId, Arc<Agent>>>>,
    observers: Arc<Mutex<Vec<LifecycleObserver>>>,
    setup_observers: Arc<Mutex<Vec<SetupObserver>>>,
}

impl LiveAgentRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert an already-composed agent, mirroring oracle `enter`: the agent
    /// id must match its session id, and one exact id may be live only once.
    /// The created edge is published after insertion commits.
    pub fn register(&self, agent: Arc<Agent>) -> Result<(), AgentError> {
        self.enter(&agent)?;
        self.set_up(&agent);
        self.publish(&agent, AgentLifecycleEdge::Created);
        Ok(())
    }

    /// As [`Self::register`], for an agent whose creator still sets it up and
    /// then calls [`Self::set_up`].
    pub fn register_for_setup(&self, agent: Arc<Agent>) -> Result<(), AgentError> {
        self.enter(&agent)?;
        self.publish(&agent, AgentLifecycleEdge::Created);
        Ok(())
    }

    /// The creator of a live agent has set it up.
    pub fn set_up(&self, agent: &Arc<Agent>) {
        let observers = self
            .setup_observers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        for observer in &observers {
            observer(agent);
        }
    }

    fn enter(&self, agent: &Arc<Agent>) -> Result<(), AgentError> {
        if agent.is_disposed() {
            return Err(AgentError::InactiveContext);
        }
        {
            let mut guard = self.agents.write().expect("agent registry poisoned");
            if guard.contains_key(&agent.id()) {
                return Err(AgentError::AlreadyRegistered(agent.id()));
            }
            guard.insert(agent.id(), agent.clone());
        }
        Ok(())
    }

    /// Compose and register one agent over an already-materialized session in
    /// a single transaction: composition validation failure or a registration
    /// collision leaves nothing published. This is both the fresh-creation
    /// path (new empty session) and the cold-resume activation path (session
    /// reconstructed from persistence): inbox state, turn position, and
    /// header lineage are recovered from the durable log either way.
    pub fn activate(
        &self,
        session: LiveSession,
        options: AgentOptions,
    ) -> Result<Arc<Agent>, AgentError> {
        let agent = Agent::compose(session, options)?;
        self.register(agent.clone())?;
        Ok(agent)
    }

    /// Compose and register with an explicit execution-scope key.
    pub fn activate_with_scope(
        &self,
        session: LiveSession,
        options: AgentOptions,
        scope_key: ScopeKey,
    ) -> Result<Arc<Agent>, AgentError> {
        let agent = Agent::compose_with_scope(session, options, scope_key)?;
        self.register(agent.clone())?;
        Ok(agent)
    }

    /// Look up a live agent. The returned `Arc` is the same allocation on
    /// every lookup of one live registration.
    pub fn get(&self, id: &SessionId) -> Option<Arc<Agent>> {
        self.agents
            .read()
            .expect("agent registry poisoned")
            .get(id)
            .cloned()
    }

    /// All live agents, in no guaranteed order.
    pub fn list(&self) -> Vec<Arc<Agent>> {
        self.agents
            .read()
            .expect("agent registry poisoned")
            .values()
            .cloned()
            .collect()
    }

    /// Stop every running turn with the `disposed` cause, keeping the queued
    /// messages, and wait up to `limit` for them to store what they have.
    /// Returns whether all of them ended.
    pub async fn stop_turns(&self, limit: std::time::Duration) -> bool {
        let mut running = self.list();
        running.retain(|agent| agent.active_turn().is_some());
        for agent in &running {
            // With the inbox kept nothing is written, so this cannot fail.
            let _ = agent.cancel(CancelCause::Disposed, true);
        }
        let ended = async {
            for agent in &running {
                agent.when_idle().await;
            }
        };
        dsh_prelude::tokio::time::timeout(limit, ended).await.is_ok()
    }

    pub fn get_by_scope(&self, scope: ScopeKey) -> Option<Arc<Agent>> {
        self.agents
            .read()
            .expect("agent registry poisoned")
            .values()
            .find(|agent| agent.scope_key() == scope)
            .cloned()
    }

    /// Dispose and remove one live agent. The agent's scope is disposed
    /// before removal publishes the disposed edge, mirroring the oracle
    /// ordering (driver quiescence, scope unwind, then `agent/disposed`).
    /// Idempotent: removing an absent id returns `None`.
    pub fn dispose(&self, id: &SessionId) -> Option<Arc<Agent>> {
        let agent = self
            .agents
            .write()
            .expect("agent registry poisoned")
            .remove(id);
        if let Some(agent) = &agent {
            agent.dispose();
            self.publish(agent, AgentLifecycleEdge::Disposed);
        }
        agent
    }

    /// A delayed owner must never dispose a replacement registered under the same id.
    pub fn dispose_if_same(&self, expected: &Arc<Agent>) -> bool {
        let id = expected.id();
        {
            let mut agents = self.agents.write().expect("agent registry poisoned");
            if !agents.get(&id).is_some_and(|agent| Arc::ptr_eq(agent, expected)) {
                return false;
            }
            agents.remove(&id);
        }
        expected.dispose();
        self.publish(expected, AgentLifecycleEdge::Disposed);
        true
    }

    /// Subscribe to lifecycle edges. Created edges fire after insertion;
    /// disposed edges after the agent's own disposal settles.
    pub fn observe_lifecycle(
        &self,
        observer: impl Fn(&Arc<Agent>, AgentLifecycleEdge) + Send + Sync + 'static,
    ) {
        self.observers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Arc::new(observer));
    }

    pub fn observe_lifecycle_prepend(
        &self,
        observer: impl Fn(&Arc<Agent>, AgentLifecycleEdge) + Send + Sync + 'static,
    ) {
        self.observers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(0, Arc::new(observer));
    }

    /// Called once for each new agent, when its creator has set it up: what
    /// fills in only what the creator left open belongs here.
    pub fn observe_setup(&self, observer: impl Fn(&Arc<Agent>) + Send + Sync + 'static) {
        self.setup_observers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Arc::new(observer));
    }

    /// Calls every observer on a snapshot taken without holding the lock, so
    /// an observer may subscribe re-entrantly and one that panics cannot
    /// poison the list for every later lifecycle edge.
    fn publish(&self, agent: &Arc<Agent>, edge: AgentLifecycleEdge) {
        let observers = self
            .observers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        for observer in &observers {
            observer(agent, edge);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::session_header::{SessionHeader, SessionOrigin};
    use dsh_prelude::serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn header(id: &str) -> SessionHeader {
        SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from(id),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: Some("/tmp".into()),
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        }
    }

    fn session(id: &str) -> LiveSession {
        LiveSession::new(header(id), vec![]).unwrap()
    }

    fn compose(id: &str) -> Arc<Agent> {
        Agent::compose(session(id), AgentOptions::default()).unwrap()
    }

    // ---- identity semantics (oracle: store.get(id)?.agent identity) ----

    #[test]
    fn registry_preserves_object_identity_across_lookups() {
        let registry = LiveAgentRegistry::new();
        let agent = compose("s-1");
        registry.register(agent.clone()).unwrap();
        let first = registry.get(&SessionId::from("s-1")).unwrap();
        let second = registry.get(&SessionId::from("s-1")).unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        assert!(Arc::ptr_eq(&first, &agent));
        let listed = registry.list();
        assert_eq!(listed.len(), 1);
        assert!(Arc::ptr_eq(&listed[0], &agent));
    }

    #[test]
    fn registry_rejects_id_collision_and_reattaches_after_disposal() {
        let registry = LiveAgentRegistry::new();
        registry.register(compose("s-1")).unwrap();
        let collision = registry.register(compose("s-1"));
        assert!(matches!(collision, Err(AgentError::AlreadyRegistered(_))));
        // Removal of one exact entry frees the id for a later lifecycle.
        let removed = registry.dispose(&SessionId::from("s-1")).unwrap();
        assert!(removed.is_disposed());
        assert!(registry.get(&SessionId::from("s-1")).is_none());
        registry.register(compose("s-1")).unwrap();
        assert!(registry.get(&SessionId::from("s-1")).is_some());
    }

    #[test]
    fn registry_publishes_created_and_disposed_edges_in_order() {
        let registry = LiveAgentRegistry::new();
        let edges = Arc::new(Mutex::new(Vec::new()));
        let sink = edges.clone();
        registry.observe_lifecycle(move |_agent, edge| {
            sink.lock().unwrap().push(edge);
        });
        registry.register(compose("s-1")).unwrap();
        registry.dispose(&SessionId::from("s-1"));
        assert_eq!(
            *edges.lock().unwrap(),
            vec![AgentLifecycleEdge::Created, AgentLifecycleEdge::Disposed]
        );
    }

    #[test]
    fn an_agent_its_creator_sets_up_is_filled_in_afterwards() {
        let registry = LiveAgentRegistry::new();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let sink = heard.clone();
        registry.observe_lifecycle(move |agent, edge| sink.lock().unwrap().push(format!("{} {edge:?}", agent.id())));
        let sink = heard.clone();
        registry.observe_setup(move |agent| sink.lock().unwrap().push(format!("{} set up", agent.id())));
        registry.register(compose("plain")).unwrap();
        assert_eq!(std::mem::take(&mut *heard.lock().unwrap()), ["plain set up", "plain Created"]);
        let agent = compose("own");
        registry.register_for_setup(agent.clone()).unwrap();
        assert_eq!(std::mem::take(&mut *heard.lock().unwrap()), ["own Created"]);
        registry.set_up(&agent);
        assert_eq!(*heard.lock().unwrap(), ["own set up"]);
        assert!(registry.register_for_setup(compose("own")).is_err());
    }

    // ---- session binding ----

    #[test]
    fn agent_identity_is_session_identity() {
        let agent = compose("s-9");
        assert_eq!(agent.id(), SessionId::from("s-9"));
        assert_eq!(agent.session().id(), agent.id());
        assert!(!agent.is_subagent());
    }

    #[test]
    fn subagent_origin_is_read_from_the_session_header() {
        let mut subagent_header = header("sub-1");
        subagent_header.origin = Some(SessionOrigin::Subagent);
        let session = LiveSession::new(subagent_header, vec![]).unwrap();
        let agent = Agent::compose(session, AgentOptions::default()).unwrap();
        assert!(agent.is_subagent());
    }

    #[test]
    fn append_event_commits_through_session_validation() {
        let agent = compose("s-2");
        agent
            .append_event(
                "model/selection",
                json!({ "provider": "deepseek", "model": "deepseek-chat" }),
            )
            .unwrap();
        assert_eq!(agent.events().len(), 1);
        assert_eq!(agent.events()[0].kind, "model/selection");
        // Non-surface events forbid surfaceOp, but the agent append path does
        // not weaken validation: invalid lossless JSON is rejected.
        let err = agent
            .append_event("request/header", json!({ "header": { "system": "x" } }))
            .unwrap_err();
        assert!(matches!(err, AgentError::Session(_)));
        assert_eq!(agent.events().len(), 1);
    }

    #[test]
    fn request_header_config_folds_latest_recorded_header() {
        let agent = compose("s-3");
        assert!(agent.request_header().is_none());
        agent
            .append_event(
                "request/header",
                json!({ "header": { "config": { "provider": "deepseek", "model": "deepseek-chat" } }, "reason": "initial" }),
            )
            .unwrap();
        let config = agent.request_header_config().unwrap();
        assert_eq!(config["provider"], "deepseek");
        assert_eq!(config["model"], "deepseek-chat");
    }

    // ---- durable inbox semantics (oracle inbox.ts + projection fold) ----

    #[test]
    fn inject_records_durable_splice_and_notifies_without_waking() {
        let agent = compose("s-4");
        let wakes = Arc::new(AtomicUsize::new(0));
        let counter = wakes.clone();
        agent.observe_wake(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let inserted = Arc::new(Mutex::new(Vec::new()));
        let sink = inserted.clone();
        agent.observe_inbox(move |notification| {
            if let InboxNotification::Inserted(message) = notification {
                sink.lock().unwrap().push(message.id().to_owned());
            }
        });
        agent
            .inject_user_message("directory changed", "working-directory")
            .unwrap();
        assert_eq!(wakes.load(Ordering::SeqCst), 0);
        let state = agent.inbox_state();
        assert_eq!(state.next_step.len(), 1);
        assert!(state.next_turn.is_empty());
        let message = &state.next_step[0];
        assert_eq!(message.as_value()["role"], "user");
        assert_eq!(message.as_value()["source"]["kind"], "working-directory");
        assert_eq!(
            message.as_value()["content"][0]["text"],
            "directory changed"
        );
        // The splice is durable: one agent/inbox/spliced event committed.
        assert_eq!(agent.events().len(), 1);
        assert_eq!(agent.events()[0].kind, "agent/inbox/spliced");
        assert_eq!(agent.events()[0].data["target"], "next-step");
        assert_eq!(inserted.lock().unwrap().len(), 1);
    }

    #[test]
    fn cold_activation_reconstructs_pending_inbox_from_the_log() {
        let session = session("s-5");
        let warm = Agent::compose(session.clone(), AgentOptions::default()).unwrap();
        warm.inject_user_message("first", "user").unwrap();
        warm.followup(UserMessage::new_text("second", "user"))
            .unwrap();
        drop(warm);
        // Cold activation: a fresh object over the same durable log recovers
        // both lanes exactly where the previous lifecycle left them.
        let cold = Agent::compose(session, AgentOptions::default()).unwrap();
        let state = cold.inbox_state();
        assert_eq!(state.next_step.len(), 1);
        assert_eq!(state.next_turn.len(), 1);
        assert_eq!(state.next_step[0].as_value()["content"][0]["text"], "first");
        assert_eq!(
            state.next_turn[0].as_value()["content"][0]["text"],
            "second"
        );
    }

    #[test]
    fn invalid_persisted_splice_history_fails_composition_loudly() {
        let session = session("s-6");
        session
            .append(dsh_core_session::units::u023a::SessionEventInput {
                kind: "agent/inbox/spliced".into(),
                // start beyond the lane length: exactly the oracle fold's rejection.
                data: json!({ "target": "next-turn", "start": 5, "inserted": [] }),
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .unwrap();
        let err = Agent::compose(session, AgentOptions::default()).unwrap_err();
        assert!(matches!(err, AgentError::InvalidInboxHistory(_)));
        assert!(err.to_string().contains("session seq 0"));
    }

    #[test]
    fn duplicate_message_id_is_rejected_without_committing() {
        let agent = compose("s-7");
        let message = UserMessage::new_text("hello", "user");
        let duplicate = UserMessage::from_value(message.as_value().clone()).unwrap();
        agent.inbox_append(InboxTarget::NextTurn, message).unwrap();
        let before = agent.events().len();
        let err = agent
            .inbox_append(InboxTarget::NextStep, duplicate)
            .unwrap_err();
        assert!(matches!(err, AgentError::InvalidSplice(_)));
        assert!(err.to_string().contains("is already pending"));
        // No durable event committed and the live fold is untouched.
        assert_eq!(agent.events().len(), before);
        assert!(agent.inbox_state().next_step.is_empty());
        assert_eq!(agent.inbox_state().next_turn.len(), 1);
    }

    #[test]
    fn clear_cancels_next_step_before_next_turn() {
        let agent = compose("s-8");
        agent
            .followup(UserMessage::new_text("turn", "user"))
            .unwrap();
        agent.steer(UserMessage::new_text("step", "user")).unwrap();
        agent.cancel(CancelCause::User, false).unwrap();
        assert!(agent.inbox_state().next_turn.is_empty());
        assert!(agent.inbox_state().next_step.is_empty());
        let events = agent.events();
        let kinds: Vec<(&str, &str)> = events
            .iter()
            .filter(|event| event.kind == "agent/inbox/spliced")
            .map(|event| {
                (
                    event.data["target"].as_str().unwrap_or(""),
                    event.data["outcome"].as_str().unwrap_or(""),
                )
            })
            .collect();
        // Insertions first, then the two cancellation splices in oracle order.
        assert_eq!(
            kinds,
            vec![
                ("next-turn", ""),
                ("next-step", ""),
                ("next-step", "canceled"),
                ("next-turn", "canceled"),
            ]
        );
    }

    #[test]
    fn cancel_with_keep_inbox_preserves_pending_work() {
        let agent = compose("s-10");
        agent
            .followup(UserMessage::new_text("kept", "user"))
            .unwrap();
        agent.cancel(CancelCause::User, true).unwrap();
        assert_eq!(agent.inbox_state().next_turn.len(), 1);
    }

    #[test]
    fn splice_marks_removals_canceled_and_notifies_replacement_insertions() {
        let agent = compose("splice-oracle");
        let notifications = Arc::new(Mutex::new(Vec::new()));
        let sink = notifications.clone();
        agent.observe_inbox(move |notification| {
            sink.lock().unwrap().push(notification);
        });
        let first = UserMessage::new_text("first", "user");
        let second = UserMessage::new_text("second", "user");
        let replacement = UserMessage::new_text("replacement", "user");
        agent
            .splice_inbox(InboxTarget::NextTurn, 0, 0, vec![first, second])
            .unwrap();
        let removed = agent
            .splice_inbox(InboxTarget::NextTurn, 1, 1, vec![replacement.clone()])
            .unwrap();

        assert_eq!(removed.len(), 1);
        let events = agent.events();
        let replacement_event = events.last().unwrap();
        assert_eq!(replacement_event.data["outcome"], "canceled");
        let replacement_id = replacement.id().to_owned();
        let removed_id = removed[0].id().to_owned();
        let observed = notifications.lock().unwrap();
        assert!(
            observed
                .iter()
                .any(|notification| matches!(notification, InboxNotification::Discarded(message) if message.id() == removed_id))
        );
        assert!(
            observed
                .iter()
                .any(|notification| matches!(notification, InboxNotification::Inserted(message) if message.id() == replacement_id))
        );
    }

    #[test]
    fn numeric_splice_coordinates_normalize_like_the_oracle() {
        let agent = compose("splice-numeric");
        let first = UserMessage::new_text("first", "user");
        let second = UserMessage::new_text("second", "user");
        agent
            .splice_inbox_numeric(
                InboxTarget::NextTurn,
                f64::NAN,
                f64::NAN,
                vec![first.clone(), second.clone()],
            )
            .unwrap();
        assert_eq!(agent.inbox_state().next_turn.len(), 2);

        let removed = agent
            .splice_inbox_numeric(InboxTarget::NextTurn, -1.0, 1.0, Vec::new())
            .unwrap();
        assert_eq!(removed, vec![second]);
        assert_eq!(agent.inbox_state().next_turn, vec![first]);

        let appended = UserMessage::new_text("appended", "user");
        agent
            .splice_inbox_numeric(
                InboxTarget::NextTurn,
                f64::INFINITY,
                f64::INFINITY,
                vec![appended.clone()],
            )
            .unwrap();
        assert_eq!(agent.inbox_state().next_turn[1], appended);
    }

    #[test]
    fn no_op_splice_does_not_commit_or_notify() {
        let agent = compose("splice-noop");
        let notifications = Arc::new(AtomicUsize::new(0));
        let counter = notifications.clone();
        agent.observe_inbox(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let removed = agent
            .splice_inbox(InboxTarget::NextTurn, 0, 0, Vec::new())
            .unwrap();
        assert!(removed.is_empty());
        assert!(agent.events().is_empty());
        assert_eq!(notifications.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn replace_and_remove_pending_messages_by_identity() {
        let agent = compose("splice-identity");
        let original = UserMessage::new_text("original", "user");
        let replacement = UserMessage::new_text("replacement", "user");
        agent
            .inbox_append(InboxTarget::NextStep, original.clone())
            .unwrap();

        assert!(
            agent
                .replace_inbox_message(original.id(), replacement.clone())
                .unwrap()
        );
        assert!(
            !agent
                .replace_inbox_message(original.id(), UserMessage::new_text("missing", "user"))
                .unwrap()
        );
        assert_eq!(agent.inbox_state().next_step[0].id(), replacement.id());
        assert!(agent.remove_inbox_message(replacement.id()).unwrap());
        assert!(!agent.remove_inbox_message(replacement.id()).unwrap());
        assert!(agent.inbox_state().next_step.is_empty());
    }

    #[test]
    fn claim_takes_next_step_then_one_turn() {
        let agent = compose("s-11");
        agent.steer(UserMessage::new_text("steer", "user")).unwrap();
        agent
            .followup(UserMessage::new_text("first", "user"))
            .unwrap();
        agent
            .followup(UserMessage::new_text("second", "user"))
            .unwrap();
        let claimed = agent.claim_inbox(InboxTarget::NextTurn, 1).unwrap();
        assert_eq!(claimed.len(), 2);
        assert_eq!(claimed[0].as_value()["content"][0]["text"], "steer");
        assert_eq!(claimed[1].as_value()["content"][0]["text"], "first");
        // One queued turn survives for its own turn boundary.
        assert_eq!(agent.inbox_state().next_turn.len(), 1);
    }

    #[test]
    fn a_step_that_never_starts_gives_its_messages_back() {
        let agent = compose("s-claim");
        let queued = || -> Vec<String> {
            let texts = |message: &UserMessage| message.as_value()["content"][0]["text"].as_str().unwrap().to_owned();
            agent.inbox_state().next_turn.iter().map(texts).collect()
        };
        for text in ["first", "second"] {
            agent.followup(UserMessage::new_text(text, "user")).unwrap();
        }
        agent.steer(UserMessage::new_text("steer", "user")).unwrap();
        agent.claim_inbox(InboxTarget::NextTurn, 1).unwrap();
        agent.return_claim().unwrap();
        assert_eq!(queued(), ["steer", "first", "second"]);
        agent.return_claim().unwrap();
        assert_eq!(queued().len(), 3, "given back once");

        // A step that started keeps them, and so does a cleared queue.
        agent.claim_inbox(InboxTarget::NextTurn, 2).unwrap();
        agent.settle_claim();
        agent.return_claim().unwrap();
        assert_eq!(queued(), ["first", "second"]);
        agent.claim_inbox(InboxTarget::NextTurn, 3).unwrap();
        agent.clear_inbox().unwrap();
        agent.return_claim().unwrap();
        assert!(queued().is_empty());
    }

    /// Subagents report from their own threads while the driver claims input.
    #[test]
    fn concurrent_inserts_and_claims_lose_no_message() {
        const SENDERS: usize = 8;
        const MESSAGES: usize = 200;
        let agent = compose("s-concurrent-inbox");
        let start = std::sync::Barrier::new(SENDERS + 1);
        let sending = AtomicUsize::new(SENDERS);
        let mut claimed = Vec::new();
        std::thread::scope(|scope| {
            for sender in 0..SENDERS {
                let (agent, start, sending) = (&agent, &start, &sending);
                scope.spawn(move || {
                    start.wait();
                    for index in 0..MESSAGES {
                        agent
                            .inject_user_message(&format!("{sender}-{index}"), "subagent")
                            .unwrap();
                    }
                    sending.fetch_sub(1, Ordering::SeqCst);
                });
            }
            start.wait();
            loop {
                let done = sending.load(Ordering::SeqCst) == 0;
                claimed.extend(agent.claim_inbox(InboxTarget::NextStep, 1).unwrap());
                if done {
                    break;
                }
            }
        });
        let ids: std::collections::HashSet<_> = claimed.iter().map(UserMessage::id).collect();
        assert_eq!((claimed.len(), ids.len()), (SENDERS * MESSAGES, SENDERS * MESSAGES));
        assert!(!agent.inbox_state().has_pending());
        assert_eq!(fold_inbox_events(&agent.events()).unwrap(), InboxState::default());
    }

    #[test]
    fn an_observer_cannot_splice_from_its_publishing_thread() {
        let agent = compose("s-reentrant-inbox");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (from_inbox, sink) = (Arc::downgrade(&agent), seen.clone());
        agent.observe_inbox(move |notification| {
            if matches!(notification, InboxNotification::Inserted(_)) {
                let agent = from_inbox.upgrade().unwrap();
                sink.lock().unwrap().push(agent.inject_user_message("inbox", "test").is_err());
            }
        });
        let (from_session, sink) = (Arc::downgrade(&agent), seen.clone());
        agent.session().observe(Arc::new(move |event| {
            let agent = from_session.upgrade().unwrap();
            if event.seq.get() == 0 {
                sink.lock().unwrap().push(agent.inject_user_message("session", "test").is_err());
                // Nothing is pending yet, so there is nothing to refuse.
                agent.clear_inbox().unwrap();
            }
        }));
        agent.inject_user_message("first", "test").unwrap();
        assert_eq!(*seen.lock().unwrap(), [true, true]);
        agent.claim_inbox(InboxTarget::NextStep, 1).unwrap();
        agent.inject_user_message("later", "test").unwrap();
        assert_eq!(agent.inbox_state().next_step.len(), 1);
    }

    // ---- lifecycle and activation ----

    #[test]
    fn assert_active_rejects_after_disposal_with_fiber_spelling() {
        let agent = compose("s-12");
        assert!(agent.assert_active().is_ok());
        agent.dispose();
        assert!(agent.is_disposed());
        let err = agent.assert_active().unwrap_err();
        assert_eq!(err, AgentError::InactiveContext);
        assert_eq!(err.to_string(), "inactive context");
    }

    #[tokio::test]
    async fn disposal_runs_registered_effects_newest_first_and_late_effects_run_at_once() {
        let agent = compose("s-effects");
        let order = Arc::new(Mutex::new(Vec::new()));
        for label in ["first", "second"] {
            let order = order.clone();
            assert!(agent.effect(move || async move { order.lock().unwrap().push(label) }));
        }
        assert!(order.lock().unwrap().is_empty(), "effects wait for disposal");
        agent.dispose();
        agent.dispose();
        let late = order.clone();
        assert!(agent.effect(move || async move { late.lock().unwrap().push("late") }));
        for _ in 0..200 {
            if order.lock().unwrap().len() == 3 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let seen = order.lock().unwrap().clone();
        assert_eq!(seen.len(), 3);
        assert!(seen.contains(&"first") && seen.contains(&"second") && seen.contains(&"late"));
    }

    #[test]
    fn effects_without_a_runtime_report_failure() {
        let agent = compose("s-effects-none");
        agent.dispose();
        assert!(!agent.effect(|| async {}));
    }

    #[test]
    fn status_transitions_publish_to_observers() {
        let agent = compose("s-13");
        assert_eq!(agent.status(), AgentRuntimeStatus::Idle);
        let transitions = Arc::new(Mutex::new(Vec::new()));
        let sink = transitions.clone();
        agent.observe_status(move |status| {
            sink.lock().unwrap().push(status);
        });
        agent.begin_driver_turn(1).unwrap();
        assert_eq!(agent.status(), AgentRuntimeStatus::Running);
        assert_eq!(agent.active_turn(), Some(1));
        // A second driver cannot claim the agent.
        assert!(matches!(
            agent.begin_driver_turn(2),
            Err(AgentError::Busy(_))
        ));
        agent.end_driver_turn(1);
        assert_eq!(agent.status(), AgentRuntimeStatus::Idle);
        assert_eq!(agent.active_turn(), None);
        assert_eq!(
            *transitions.lock().unwrap(),
            vec![AgentRuntimeStatus::Running, AgentRuntimeStatus::Idle]
        );
    }

    #[test]
    fn renewing_a_driver_turn_replaces_cancellation_without_a_status_transition() {
        let agent = compose("s-13-renewal");
        let transitions = Arc::new(Mutex::new(Vec::new()));
        let sink = transitions.clone();
        agent.observe_status(move |status| {
            sink.lock().unwrap().push(status);
        });
        let first = agent.begin_driver_turn(1).unwrap();
        let renewed = agent.renew_driver_turn(2, false).unwrap();
        assert_eq!(agent.active_turn(), Some(2));
        agent.cancel(CancelCause::User, false).unwrap();
        assert_eq!(first.cause(), None);
        assert_eq!(renewed.cause(), Some(CancelCause::User));
        assert_eq!(agent.status(), AgentRuntimeStatus::Running);
        assert_eq!(
            *transitions.lock().unwrap(),
            vec![AgentRuntimeStatus::Running]
        );
    }

    #[test]
    fn waking_input_after_abort_is_reclassified_to_next_turn() {
        let agent = compose("s-14");
        agent.begin_driver_turn(1).unwrap();
        agent.cancel(CancelCause::User, false).unwrap();
        // Oracle send(): waking input cannot join an aborted activity.
        agent
            .send(
                UserMessage::new_text("late", "user"),
                InboxTarget::NextStep,
                true,
            )
            .unwrap();
        assert_eq!(agent.inbox_state().next_turn.len(), 1);
        assert!(agent.inbox_state().next_step.is_empty());
    }

    #[test]
    fn options_roundtrip_and_validation() {
        let agent = compose("s-15");
        assert!(agent.options().provider.is_none());
        agent
            .set_options(AgentOptions {
                provider: Some("deepseek".into()),
                model: Some("deepseek-chat".into()),
                reasoning_effort: None,
                max_tokens: Some(4096),
            })
            .unwrap();
        assert_eq!(agent.options().model.as_deref(), Some("deepseek-chat"));
        assert!(
            agent
                .set_options(AgentOptions {
                    max_tokens: Some(0),
                    ..AgentOptions::default()
                })
                .is_err()
        );
        // Failed validation did not mutate the live options.
        assert_eq!(agent.options().model.as_deref(), Some("deepseek-chat"));
    }

    #[dsh_prelude::tokio::test]
    async fn maintenance_claims_idle_and_releases_to_wake() {
        let agent = compose("s-16");
        let signal_seen = Arc::new(AtomicUsize::new(0));
        let seen = signal_seen.clone();
        let result = agent
            .run_maintenance(move |signal| {
                seen.fetch_add(1, Ordering::SeqCst);
                async move { signal.cause().is_none() }
            })
            .await;
        assert_eq!(result.unwrap(), true);
        assert_eq!(signal_seen.load(Ordering::SeqCst), 1);
        assert_eq!(agent.status(), AgentRuntimeStatus::Idle);
    }

    #[test]
    fn wake_asks_for_a_turn_only_while_something_waits() {
        let agent = compose("stopped");
        let wakes = Arc::new(AtomicUsize::new(0));
        let seen = wakes.clone();
        agent.observe_wake(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
        agent.wake();
        assert_eq!(wakes.load(Ordering::SeqCst), 0);
        agent.inject(UserMessage::new_text("left behind", "user")).unwrap();
        agent.wake();
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
        assert!(agent.inbox_state().has_pending());
    }

    #[test]
    fn scheduled_driver_wake_excludes_maintenance_until_phase_handoff() {
        let agent = compose("scheduled");
        agent.inject(UserMessage::new_text("context", "plugin")).unwrap();
        drop(agent.begin_maintenance().unwrap());
        let wake = agent.reserve_driver_wake().unwrap();
        assert!(agent.begin_maintenance().is_err());
        agent.begin_driver_turn(1).unwrap();
        drop(wake);
        assert!(agent.begin_maintenance().is_err());
        agent.end_driver_turn(1);
        let maintenance = agent.begin_maintenance().unwrap();
        assert!(agent.reserve_driver_wake().is_none());
        drop(maintenance);
        drop(agent.reserve_driver_wake().unwrap());
        assert!(agent.begin_maintenance().is_ok());
    }

    #[test]
    fn a_planned_turn_keeps_the_agent_from_being_idle() {
        use dsh_prelude::futures::FutureExt;
        let agent = compose("planned");
        let idle = || agent.when_idle().now_or_never().is_some();
        assert!(idle() && !agent.is_driven());
        let wake = agent.reserve_driver_wake().unwrap();
        assert!(!idle() && agent.is_driven());
        let open = agent.open_driver();
        agent.begin_driver_turn(1).unwrap();
        drop(wake);
        agent.end_driver_turn(1);
        // The driver still decides about input that came meanwhile.
        assert!(!idle() && !agent.is_driven());
        assert!(agent.begin_maintenance().is_ok());
        drop(open);
        assert!(idle());
        let _wake = agent.reserve_driver_wake().unwrap();
        agent.dispose();
        assert!(idle());
    }

    #[test]
    fn a_wake_during_maintenance_is_replayed_when_it_settles() {
        let agent = compose("s-18");
        let wakes = Arc::new(AtomicUsize::new(0));
        let seen = wakes.clone();
        agent.observe_wake(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
        let maintenance = agent.begin_maintenance().unwrap();
        assert!(agent.begin_maintenance().is_err());
        agent.followup(UserMessage::new_text("hi", "user")).unwrap();
        assert_eq!(wakes.load(Ordering::SeqCst), 0);
        drop(maintenance);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);

        // A cancel that clears the inbox leaves nothing to wake for.
        let maintenance = agent.begin_maintenance().unwrap();
        agent.followup(UserMessage::new_text("again", "user")).unwrap();
        agent.cancel(CancelCause::User, false).unwrap();
        assert_eq!(maintenance.signal().cause(), Some(CancelCause::User));
        drop(maintenance);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);
    }

    /// A quit ends the running turns first and leaves the queued messages.
    #[dsh_prelude::tokio::test]
    async fn stopping_all_turns_waits_for_them_and_keeps_the_queues() {
        use std::time::Duration;

        let agents = LiveAgentRegistry::default();
        let open = |id: &str| {
            let session = session(id);
            agents.activate(session, AgentOptions::default()).unwrap()
        };
        let (busy, idle, stuck) = (open("busy"), open("idle"), open("stuck"));
        for agent in [&busy, &idle] {
            agent.inject(UserMessage::new_text("queued", "user")).unwrap();
        }
        let signal = busy.begin_driver_turn(1).unwrap();
        let turn = dsh_prelude::tokio::spawn({
            let busy = busy.clone();
            async move {
                let cause = signal.cancelled().await;
                dsh_prelude::tokio::time::sleep(Duration::from_millis(30)).await;
                busy.end_driver_turn(1);
                cause
            }
        });
        dsh_prelude::tokio::task::yield_now().await;
        assert!(agents.stop_turns(Duration::from_secs(20)).await);
        assert!(busy.active_turn().is_none());
        assert_eq!(turn.await.unwrap(), CancelCause::Disposed);
        for agent in [&busy, &idle] {
            assert_eq!(agent.inbox_state().next_step.len(), 1);
        }

        // One that does not stop holds the caller up only so long.
        let _signal = stuck.begin_driver_turn(1).unwrap();
        assert!(!agents.stop_turns(Duration::from_millis(50)).await);
    }

    #[dsh_prelude::tokio::test]
    async fn when_idle_resolves_after_activity() {
        let agent = compose("s-17");
        agent.begin_driver_turn(1).unwrap();
        let clone = agent.clone();
        let waiter = dsh_prelude::tokio::spawn(async move {
            clone.when_idle().await;
        });
        dsh_prelude::tokio::task::yield_now().await;
        assert!(!waiter.is_finished());
        agent.end_driver_turn(1);
        waiter.await.unwrap();
    }
}

#[cfg(test)]
mod model_selection_tests {
    use super::*;
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::session_header::SessionHeader;
    use dsh_prelude::serde_json::json;

    #[test]
    fn model_current_precedence_recorded_then_header_then_options() {
        let header = SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from("m-1"),
            created_at: 1,
            is_seeded: false,
            cwd: None,
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: None,
        };
        let session = LiveSession::new(header, vec![]).unwrap();
        let agent = Agent::compose(
            session,
            AgentOptions {
                provider: Some("deepseek".into()),
                model: Some("deepseek-chat".into()),
                reasoning_effort: None,
                max_tokens: None,
            },
        )
        .unwrap();
        // Live options supply the route before any recording, but they never
        // suppress an explicit durable selection record.
        assert_eq!(agent.model_current().unwrap().model, "deepseek-chat");
        assert!(
            agent.model_selection_record_needed(&crate::units::u031b::ModelSelection {
                provider: "deepseek".into(),
                model: "deepseek-chat".into(),
                reasoning_effort: None,
            })
        );
        agent
            .append_event(
                "model/selection",
                json!({ "provider": "deepseek", "model": "deepseek-reasoner" }),
            )
            .unwrap();
        assert_eq!(agent.model_current().unwrap().model, "deepseek-reasoner");
        assert!(
            !agent.model_selection_record_needed(&crate::units::u031b::ModelSelection {
                provider: "deepseek".into(),
                model: "deepseek-reasoner".into(),
                reasoning_effort: None,
            })
        );
    }
}
