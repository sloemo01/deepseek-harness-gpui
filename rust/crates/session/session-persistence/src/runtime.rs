//! Runtime composition seam over a durable Session persistence backend.
//!
//! The backend traits own bytes and write leases. This module owns the next
//! composition layer the oracle places in the agent lifecycle: construct or
//! restore a materialized `LiveSession`, route every committed live event into
//! exactly one writer handle in commit order, provide an explicit flush
//! barrier, and close the writer when the live lifecycle ends.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId;
use dsh_core::session_header::SessionHeader;
use dsh_core_agent::units::u031b::AgentOptions;
use dsh_core_agent::{Agent, AgentError, AgentLifecycleEdge, LiveAgentRegistry};
use dsh_core_session::units::u023a::{
    LiveSession, OpenTurnCloseCause, SessionEventPublication, SessionRuntimeError, SessionStore,
    open_turn_closers, prepare_snapshot_seed_events,
};
use dsh_prelude::tokio::sync::{mpsc, oneshot};
use dsh_session_session_projection::integration::SessionProjectionRuntime;

use crate::{
    ParentForkSource, SessionAccess, SessionHandle, SessionPersistence,
    SessionPersistenceCreateOptions, SessionPersistenceError,
};

/// Service value published as `sessionPersistence` in a Cordis runtime.
///
/// Rust service values are concrete typed objects; this wrapper carries the
/// backend trait object without making consumers depend on one physical
/// backend implementation.
pub struct SessionPersistenceService {
    backend: Arc<dyn SessionPersistence>,
}

impl SessionPersistenceService {
    pub fn new(backend: Arc<dyn SessionPersistence>) -> Self {
        Self { backend }
    }

    pub fn backend(&self) -> Arc<dyn SessionPersistence> {
        self.backend.clone()
    }
}

impl std::ops::Deref for SessionPersistenceService {
    type Target = dyn SessionPersistence;

    fn deref(&self) -> &Self::Target {
        self.backend.as_ref()
    }
}

impl fmt::Debug for SessionPersistenceService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionPersistenceService")
            .finish_non_exhaustive()
    }
}

/// Failure produced by the persistence/lifecycle composition seam.
#[derive(Debug)]
pub enum SessionPersistenceRuntimeError {
    Persistence(SessionPersistenceError),
    Session(SessionRuntimeError),
    Agent(AgentError),
    AlreadyExists(SessionId),
    AlreadyOwned(SessionId),
    NotFound(SessionId),
    WorkerClosed(SessionId),
    Join(String),
}

impl fmt::Display for SessionPersistenceRuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Persistence(error) => write!(f, "{error}"),
            Self::Session(error) => write!(f, "{error}"),
            Self::Agent(error) => write!(f, "{error}"),
            Self::AlreadyExists(id) => write!(f, "session \"{id}\" already exists"),
            Self::AlreadyOwned(id) => {
                write!(
                    f,
                    "session \"{id}\" is already owned by an active write handle"
                )
            }
            Self::NotFound(id) => write!(f, "session \"{id}\" not found"),
            Self::WorkerClosed(id) => {
                write!(f, "session \"{id}\" persistence worker closed unexpectedly")
            }
            Self::Join(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for SessionPersistenceRuntimeError {}

impl From<SessionPersistenceError> for SessionPersistenceRuntimeError {
    fn from(value: SessionPersistenceError) -> Self {
        match value {
            SessionPersistenceError::AlreadyExists { session_id } => {
                Self::AlreadyExists(session_id)
            }
            SessionPersistenceError::AlreadyOwned { session_id } => Self::AlreadyOwned(session_id),
            SessionPersistenceError::NotFound { session_id } => Self::NotFound(session_id),
            other => Self::Persistence(other),
        }
    }
}

impl From<SessionRuntimeError> for SessionPersistenceRuntimeError {
    fn from(value: SessionRuntimeError) -> Self {
        Self::Session(value)
    }
}

impl From<AgentError> for SessionPersistenceRuntimeError {
    fn from(value: AgentError) -> Self {
        Self::Agent(value)
    }
}

type IoResult<T> = Result<T, SessionPersistenceRuntimeError>;

const LIVE_NOTIFICATION_QUEUE_CAPACITY: usize = 4;
const LIVE_APPEND_BATCH_MAX_EVENTS: usize = 64;

enum QueueItem {
    Notify,
    Flush(oneshot::Sender<Result<(), String>>),
    Close(oneshot::Sender<Result<(), String>>),
}

fn live_batch(session: &LiveSession, next_seq: u64, target_seq: u64) -> Vec<EventEnvelope> {
    let offset = usize::try_from(next_seq).unwrap_or(usize::MAX);
    let count = usize::try_from(target_seq - next_seq).unwrap_or(usize::MAX);
    session.events_from(offset, count)
}

/// Append the committed live-log suffix through `target_seq` in bounded-size
/// batches. The authoritative copy remains the live Session log; a failure
/// leaves `next_seq` at the last durable prefix so the barrier can retry the
/// exact events without an unbounded dirty-copy queue.
async fn drain_through(
    session: &LiveSession,
    handle: &mut Box<dyn SessionHandle>,
    next_seq: &mut u64,
    target_seq: u64,
) -> Result<(), String> {
    while *next_seq < target_seq {
        let batch_end = (*next_seq + LIVE_APPEND_BATCH_MAX_EVENTS as u64).min(target_seq);
        let batch = live_batch(session, *next_seq, batch_end);
        let expected = usize::try_from(batch_end - *next_seq).unwrap_or(usize::MAX);
        if batch.len() != expected {
            return Err(format!(
                "live session \"{}\" yielded {} events while draining through seq {}, expected {expected}",
                session.id(),
                batch.len(),
                batch_end,
            ));
        }
        handle
            .append(&batch)
            .await
            .map_err(|error| error.to_string())?;
        *next_seq = batch_end;
    }
    Ok(())
}

async fn drain_current(
    session: &LiveSession,
    handle: &mut Box<dyn SessionHandle>,
    next_seq: &mut u64,
) -> Result<(), String> {
    let target = session.len() as u64;
    drain_through(session, handle, next_seq, target).await
}

/// Serialize one session's write-behind stream. `session/event` notifications
/// are deliberately coalesced in a bounded control queue: a full queue already
/// contains a notification that will drain through the live log's current end,
/// so no event payload is copied into an unbounded mailbox. Append failure
/// pauses automatic retries; explicit flush/close retries from the last durable
/// prefix and reports the failure.
async fn attachment_worker(
    session: LiveSession,
    initial_event_count: usize,
    mut handle: Box<dyn SessionHandle>,
    mut receiver: mpsc::Receiver<QueueItem>,
) {
    let mut next_seq = initial_event_count as u64;
    let mut paused = false;
    let mut interval =
        dsh_prelude::tokio::time::interval(dsh_prelude::tokio::time::Duration::from_millis(200));
    interval.set_missed_tick_behavior(dsh_prelude::tokio::time::MissedTickBehavior::Delay);
    loop {
        dsh_prelude::tokio::select! {
            _ = interval.tick() => {
                if !paused {
                    paused = drain_current(&session, &mut handle, &mut next_seq).await.is_err();
                }
            }
            item = receiver.recv() => {
                let Some(item) = item else { break };
                match item {
                    QueueItem::Notify => {
                        if !paused {
                            paused = drain_current(&session, &mut handle, &mut next_seq).await.is_err();
                        }
                    }
                    QueueItem::Flush(reply) => {
                        let result = match drain_current(&session, &mut handle, &mut next_seq).await {
                            Ok(()) => {
                                paused = false;
                                handle.flush().await.map_err(|error| error.to_string())
                            }
                            Err(error) => {
                                paused = true;
                                Err(error)
                            }
                        };
                        let _ = reply.send(result);
                    }
                    QueueItem::Close(reply) => {
                        let drain = drain_current(&session, &mut handle, &mut next_seq).await;
                        let close = handle.close().await.map_err(|error| error.to_string());
                        let result = drain.and(close);
                        let _ = reply.send(result);
                        break;
                    }
                }
            }
        }
    }
}

struct Attachment {
    session: LiveSession,
    observer_id: Option<u64>,
    queue: mpsc::Sender<QueueItem>,
}

impl Attachment {
    fn notify(&self) {
        let _ = self.queue.try_send(QueueItem::Notify);
    }

    fn close_detached(&self) {
        let (reply, _) = oneshot::channel();
        let queue = self.queue.clone();
        dsh_prelude::tokio::spawn(async move {
            let _ = queue.send(QueueItem::Close(reply)).await;
        });
    }

    async fn ask(&self, close: bool) -> Result<Result<(), String>, SessionPersistenceRuntimeError> {
        let (reply, wait) = oneshot::channel();
        let item = if close {
            QueueItem::Close(reply)
        } else {
            QueueItem::Flush(reply)
        };
        let id = self.session.id();
        self.queue
            .send(item)
            .await
            .map_err(|_| SessionPersistenceRuntimeError::WorkerClosed(id.clone()))?;
        wait.await
            .map_err(|_| SessionPersistenceRuntimeError::WorkerClosed(id))
    }
}

struct RuntimeInner {
    backend: Arc<dyn SessionPersistence>,
    sessions: SessionStore,
    agents: LiveAgentRegistry,
    attachments: Mutex<HashMap<SessionId, Arc<Attachment>>>,
    projections: Mutex<Option<Arc<SessionProjectionRuntime>>>,
    event_plane_integrated: AtomicBool,
}

/// Runtime-facing persistence owner registered beside `sessionPersistence`.
///
/// This object is intentionally explicit rather than a hidden global: profile
/// composition installs one backend and one runtime owner, while tests may
/// construct independent owners over independent backends.
pub struct SessionPersistenceRuntime {
    inner: Arc<RuntimeInner>,
}

impl Clone for SessionPersistenceRuntime {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl fmt::Debug for SessionPersistenceRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionPersistenceRuntime")
            .finish_non_exhaustive()
    }
}

impl SessionPersistenceRuntime {
    pub const SERVICE_KEY: &'static str = "sessionPersistenceRuntime";
    pub const PERSISTENCE_SERVICE_KEY: &'static str = "sessionPersistence";

    /// Construct the owner over an already instantiated backend.
    pub fn new(backend: Arc<dyn SessionPersistence>) -> Self {
        Self::with_stores(backend, SessionStore::new(), LiveAgentRegistry::new())
    }

    /// Construct the owner over the Host's canonical live Session/Agent
    /// registries. Production profile composition uses this form so durable
    /// resume/create, direct consumers, and API facades observe one object
    /// plane rather than parallel stores.
    pub fn with_stores(
        backend: Arc<dyn SessionPersistence>,
        sessions: SessionStore,
        agents: LiveAgentRegistry,
    ) -> Self {
        let inner = Arc::new(RuntimeInner {
            backend,
            sessions,
            agents,
            attachments: Mutex::new(HashMap::new()),
            projections: Mutex::new(None),
            event_plane_integrated: AtomicBool::new(false),
        });
        let weak = Arc::downgrade(&inner);
        inner.agents.observe_lifecycle(move |agent, edge| {
            if edge != AgentLifecycleEdge::Disposed {
                return;
            }
            let Some(inner) = weak.upgrade() else { return };
            let id = agent.id();
            dsh_prelude::tokio::spawn(async move {
                let _ = close_attachment(&inner, &id).await;
            });
        });
        Self { inner }
    }

    pub fn backend(&self) -> Arc<dyn SessionPersistence> {
        self.inner.backend.clone()
    }

    pub fn service(&self) -> SessionPersistenceService {
        SessionPersistenceService::new(self.backend())
    }

    pub fn sessions(&self) -> SessionStore {
        self.inner.sessions.clone()
    }

    pub fn agents(&self) -> LiveAgentRegistry {
        self.inner.agents.clone()
    }

    /// Install the projection runtime after both service owners have been
    /// constructed. Installation attaches already materialized sessions, so
    /// composition order does not decide whether baseline publication is
    /// available. The runtime owns one observer plus one small facade per live
    /// session and drops those ownership edges in `close_attachment`.
    pub fn install_projection_runtime(&self, projections: Arc<SessionProjectionRuntime>) {
        let projections = {
            let mut slot = self
                .inner
                .projections
                .lock()
                .expect("projection slot poisoned");
            match slot.as_ref() {
                Some(existing) => existing.clone(),
                None => {
                    slot.replace(projections.clone());
                    projections
                }
            }
        };
        for session in self.inner.sessions.list() {
            projections.attach_retained(&session);
        }
    }

    fn integrate_event_plane(&self) {
        self.inner
            .event_plane_integrated
            .store(true, Ordering::SeqCst);
    }

    /// Read an already materialized live Session. This is the narrow cold-resume
    /// handoff consumed by Host/API adapters; it is never a storage read by itself.
    pub fn materialized_session(&self, id: &SessionId) -> Option<LiveSession> {
        self.inner.sessions.get(id)
    }

    fn attach_projections(&self, session: &LiveSession) {
        if let Some(projections) = self
            .inner
            .projections
            .lock()
            .expect("projection slot poisoned")
            .clone()
        {
            projections.attach_retained(session);
        }
    }

    fn detach_projections(&self, id: &SessionId) {
        if let Some(projections) = self
            .inner
            .projections
            .lock()
            .expect("projection slot poisoned")
            .clone()
        {
            projections.detach(id);
        }
    }

    /// Passively inspect one durable Session through a read-only handle.
    ///
    /// This is the cold observation used before resume: it does not acquire a
    /// write lease, repair the tail, enter the live store, or retain a second
    /// in-memory Session object. The returned event vector is the observation
    /// result itself rather than an additional cache copy.
    pub async fn inspect_session(&self, id: &SessionId) -> IoResult<crate::SessionInspection> {
        let handle = self.inner.backend.open(id, SessionAccess::Read).await?;
        let meta = handle.header().clone();
        let inherited_event_count = handle.inherited_event_count();
        let read = handle.read(0, None).await;
        let close = handle.close().await;
        let events = match (read, close) {
            (Ok(result), Ok(())) => result.events,
            (Err(error), _) => return Err(error.into()),
            (Ok(_), Err(error)) => return Err(error.into()),
        };
        Ok(crate::SessionInspection {
            meta,
            inherited_event_count,
            events,
        })
    }

    fn attach(&self, session: LiveSession, handle: Box<dyn SessionHandle>) -> Arc<Attachment> {
        let (queue, receiver) = mpsc::channel(LIVE_NOTIFICATION_QUEUE_CAPACITY);
        let initial_event_count = session.len();
        dsh_prelude::tokio::spawn(attachment_worker(
            session.clone(),
            initial_event_count,
            handle,
            receiver,
        ));
        let observer_id = if self.inner.event_plane_integrated.load(Ordering::SeqCst) {
            None
        } else {
            let event_queue = queue.clone();
            Some(session.observe(Arc::new(move |_event| {
                let _ = event_queue.try_send(QueueItem::Notify);
            })))
        };
        let attachment = Arc::new(Attachment {
            session,
            observer_id,
            queue,
        });
        self.inner
            .attachments
            .lock()
            .expect("persistence attachments poisoned")
            .insert(attachment.session.id(), attachment.clone());
        attachment
    }

    fn detach_without_close(&self, attachment: &Attachment) {
        if let Some(observer_id) = attachment.observer_id {
            attachment.session.unobserve(observer_id);
        }
        self.inner
            .attachments
            .lock()
            .expect("persistence attachments poisoned")
            .remove(&attachment.session.id());
    }

    /// Create and publish a fresh empty Session with write ownership.
    pub async fn create_session(&self, header: SessionHeader) -> IoResult<LiveSession> {
        self.create_session_with_seed(header, Vec::new(), None, None)
            .await
    }

    /// Create a Session whose constructor history is stored before publication.
    /// Fork creation passes the complete child constructor log through
    /// `parent_source`, matching the oracle backend transaction; ordinary seeds
    /// are appended through the acquired handle before the session enters the store.
    pub async fn create_session_with_seed(
        &self,
        header: SessionHeader,
        seed_events: Vec<EventEnvelope>,
        inherited_event_count: Option<dsh_core::ids::SessionLogOffset>,
        parent_source: Option<ParentForkSource>,
    ) -> IoResult<LiveSession> {
        let id = header.id.clone();
        if self.inner.sessions.get(&id).is_some() || self.inner.agents.get(&id).is_some() {
            return Err(SessionPersistenceRuntimeError::AlreadyOwned(id));
        }
        // The oracle agent lifecycle stores `session.snapshotEvents()` after
        // constructor validation, not the caller's pre-construction seed. In
        // particular a fork prefix receives its inherited end-seed marker here
        // before either the live Session or the backend transaction observes
        // the history. The vectors are ownership handoffs bounded by the
        // constructor log itself; no additional cached copy is retained.
        let explicit_seed = !seed_events.is_empty()
            || inherited_event_count.is_some()
            || parent_source.is_some()
            || header.is_seeded;
        let seed_events = if explicit_seed {
            prepare_snapshot_seed_events(
                &header,
                seed_events,
                inherited_event_count,
                dsh_prelude::chrono::Utc::now().timestamp_millis(),
            )
            .map_err(SessionPersistenceRuntimeError::Session)?
        } else {
            seed_events
        };
        let session = LiveSession::new(header.clone(), seed_events)?;
        let initial_count = session.len();
        let mut parent_source = parent_source;
        if let Some(source) = parent_source.as_mut() {
            source.events = session.events();
        }
        let has_parent_source = parent_source.is_some();
        let handle = self
            .inner
            .backend
            .create(
                header,
                SessionPersistenceCreateOptions {
                    inherited_event_count,
                    parent_source,
                },
            )
            .await?;
        if !has_parent_source && initial_count > 0 {
            if let Err(error) = handle.append(&session.events()).await {
                let _ = handle.close().await;
                return Err(error.into());
            }
        }
        self.attach_projections(&session);
        let attachment = self.attach(session.clone(), handle);
        if let Err(error) = self.inner.sessions.register(session.clone()) {
            self.detach_projections(&session.id());
            self.detach_without_close(&attachment);
            return Err(error.into());
        }
        Ok(session)
    }

    /// Fork a live source Session and store the child's constructor history in
    /// the same backend transaction that acquires the child writer.
    pub async fn fork_session(
        &self,
        source_id: &SessionId,
        boundary: Option<usize>,
        child_id: SessionId,
    ) -> IoResult<LiveSession> {
        let source = self
            .inner
            .sessions
            .get(source_id)
            .ok_or_else(|| SessionPersistenceRuntimeError::NotFound(source_id.clone()))?;
        let child = source.fork(boundary, child_id)?;
        let inherited = child.inherited_event_count();
        let child_events = child.events();
        let parent_source = ParentForkSource {
            session_id: source_id.clone(),
            end_seq: inherited,
            events: child_events.clone(),
        };
        let header = child.header();
        let id = header.id.clone();
        let handle = self
            .inner
            .backend
            .create(
                header,
                SessionPersistenceCreateOptions {
                    inherited_event_count: Some(inherited),
                    parent_source: Some(parent_source),
                },
            )
            .await?;
        self.attach_projections(&child);
        let attachment = self.attach(child.clone(), handle);
        if let Err(error) = self.inner.sessions.register(child.clone()) {
            self.detach_projections(&child.id());
            self.detach_without_close(&attachment);
            return Err(error.into());
        }
        debug_assert_eq!(child_events, child.events());
        let _ = id;
        Ok(child)
    }

    /// Cold-load a durable Session under write ownership, repair an interrupted
    /// tail through the same writer, materialize the exact LiveSession, and
    /// publish it for agent activation.
    pub async fn resume_session(&self, id: &SessionId) -> IoResult<LiveSession> {
        if self.inner.sessions.get(id).is_some() || self.inner.agents.get(id).is_some() {
            return Err(SessionPersistenceRuntimeError::AlreadyOwned(id.clone()));
        }
        let handle = self.inner.backend.open(id, SessionAccess::Write).await?;
        let result = async {
            let cold = handle.read(0, None).await?;
            let persisted = cold.events;
            let closers = open_turn_closers(&persisted, OpenTurnCloseCause::Interrupted);
            if !closers.is_empty() {
                handle.append(&closers).await?;
            }
            let mut events = persisted;
            events.extend(closers);
            let session = LiveSession::new(handle.header().clone(), events)
                .map_err(|error| SessionPersistenceError::InvalidArgument(error.to_string()))?;
            Ok::<LiveSession, SessionPersistenceError>(session)
        }
        .await;
        let session = match result {
            Ok(session) => session,
            Err(error) => {
                let _ = handle.close().await;
                return Err(error.into());
            }
        };
        self.attach_projections(&session);
        let attachment = self.attach(session.clone(), handle);
        if let Err(error) = self.inner.sessions.register(session.clone()) {
            self.detach_projections(&session.id());
            self.detach_without_close(&attachment);
            return Err(error.into());
        }
        Ok(session)
    }

    /// Resume when absent and atomically activate the materialized LiveSession.
    pub async fn resume_agent(
        &self,
        id: &SessionId,
        options: AgentOptions,
    ) -> IoResult<Arc<Agent>> {
        if let Some(agent) = self.inner.agents.get(id) {
            return Ok(agent);
        }
        let session = self.resume_session(id).await?;
        match self.inner.agents.activate(session, options) {
            Ok(agent) => Ok(agent),
            Err(error) => Err(error.into()),
        }
    }

    /// Activate an already materialized session through the identity-preserving registry.
    pub fn activate_agent(
        &self,
        session: LiveSession,
        options: AgentOptions,
    ) -> IoResult<Arc<Agent>> {
        Ok(self.inner.agents.activate(session, options)?)
    }

    /// Await the exact session's durability barrier. Returns false when the
    /// session has no persistence writer, matching the oracle's participation
    /// signal rather than silently pretending durability.
    pub async fn flush_session(&self, session: &LiveSession) -> IoResult<bool> {
        let attachment = {
            self.inner
                .attachments
                .lock()
                .expect("persistence attachments poisoned")
                .get(&session.id())
                .cloned()
        };
        let Some(attachment) = attachment else {
            return Ok(false);
        };
        let result = attachment.ask(false).await?;
        result.map_err(|message| SessionPersistenceRuntimeError::Join(message))?;
        Ok(true)
    }

    /// Flush every live writer and then the backend-wide barrier.
    pub async fn flush_all(&self) -> IoResult<()> {
        let attachments = {
            self.inner
                .attachments
                .lock()
                .expect("persistence attachments poisoned")
                .values()
                .cloned()
                .collect::<Vec<_>>()
        };
        let mut failures = Vec::new();
        for attachment in attachments {
            match attachment.ask(false).await {
                Ok(Ok(())) => {}
                Ok(Err(error)) => failures.push(error),
                Err(error) => failures.push(error.to_string()),
            }
        }
        if let Err(error) = self.inner.backend.flush().await {
            failures.push(error.to_string());
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(SessionPersistenceRuntimeError::Join(format!(
                "session persistence flush failed: {}",
                failures.join("; ")
            )))
        }
    }

    /// Close one live session's writer after its owner has been disposed.
    pub async fn close_session(&self, id: &SessionId) -> IoResult<()> {
        close_attachment(&self.inner, id).await
    }

    /// Close every remaining writer. Plugin teardown calls this after consumer
    /// activations have unwound, mirroring the oracle tracker disposal sweep.
    pub async fn close_all(&self) -> IoResult<()> {
        let ids = {
            self.inner
                .attachments
                .lock()
                .expect("persistence attachments poisoned")
                .keys()
                .cloned()
                .collect::<Vec<_>>()
        };
        let mut failures = Vec::new();
        for id in ids {
            if let Err(error) = close_attachment(&self.inner, &id).await {
                failures.push(error.to_string());
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(SessionPersistenceRuntimeError::Join(format!(
                "session persistence disposal failed: {}",
                failures.join("; ")
            )))
        }
    }
}

async fn close_attachment(inner: &Arc<RuntimeInner>, id: &SessionId) -> IoResult<()> {
    let attachment = {
        inner
            .attachments
            .lock()
            .expect("persistence attachments poisoned")
            .get(id)
            .cloned()
    };
    let Some(attachment) = attachment else {
        return Ok(());
    };
    if let Some(observer_id) = attachment.observer_id {
        attachment.session.unobserve(observer_id);
    }
    let result = attachment.ask(true).await?;
    inner
        .attachments
        .lock()
        .expect("persistence attachments poisoned")
        .remove(id);
    inner.sessions.remove(id);
    if let Some(projections) = inner
        .projections
        .lock()
        .expect("projection slot poisoned")
        .clone()
    {
        projections.detach(id);
    }
    result.map_err(SessionPersistenceRuntimeError::Join)
}

/// Install one persistence backend and its lifecycle owner in a Cordis context.
///
/// The service value mirrors the oracle's `sessionPersistence` contract; the
/// explicit runtime owner is additionally published for native Rust Hosts that
/// need materialization/resume/flush ownership. Both values are removed by the
/// activation teardown, whose first effect closes all open writers.
pub fn install_in_context(
    ctx: &dsh_cordis::Context,
    backend: Arc<dyn SessionPersistence>,
) -> dsh_prelude::anyhow::Result<SessionPersistenceRuntime> {
    let runtime = match (
        ctx.get::<SessionStore>("sessions"),
        ctx.get::<LiveAgentRegistry>("agents"),
    ) {
        (Some(sessions), Some(agents)) => {
            SessionPersistenceRuntime::with_stores(backend, (*sessions).clone(), (*agents).clone())
        }
        _ => SessionPersistenceRuntime::new(backend),
    };
    if let Some(plane) = ctx.get::<dsh_cordis::EventPlane>(dsh_cordis::EVENT_PLANE_SERVICE_KEY) {
        runtime.integrate_event_plane();
        runtime.sessions().set_event_plane(plane.clone());
        let event_runtime = runtime.clone();
        plane.event::<SessionEventPublication>("session/event").on(
            ctx,
            false,
            move |publication: &SessionEventPublication| {
                let attachment = event_runtime
                    .inner
                    .attachments
                    .lock()
                    .expect("persistence attachments poisoned")
                    .get(&publication.session.id())
                    .cloned();
                if let Some(attachment) = attachment {
                    attachment.notify();
                }
                Ok(())
            },
        )?;
        let dispose_runtime = runtime.clone();
        plane.event::<LiveSession>("session/disposed").on(
            ctx,
            false,
            move |session: &LiveSession| {
                let attachment = dispose_runtime
                    .inner
                    .attachments
                    .lock()
                    .expect("persistence attachments poisoned")
                    .remove(&session.id());
                if let Some(attachment) = attachment {
                    attachment.close_detached();
                }
                if let Some(projections) = dispose_runtime
                    .inner
                    .projections
                    .lock()
                    .expect("projection slot poisoned")
                    .clone()
                {
                    projections.detach(&session.id());
                }
                Ok(())
            },
        )?;
    }
    ctx.provide(
        SessionPersistenceRuntime::PERSISTENCE_SERVICE_KEY,
        Arc::new(runtime.service()),
    )?;
    ctx.provide(
        SessionPersistenceRuntime::SERVICE_KEY,
        Arc::new(runtime.clone()),
    )?;
    let closing = runtime.clone();
    ctx.effect(move || async move {
        let _ = closing.close_all().await;
    })?;
    Ok(runtime)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::ids::{SessionLogOffset, SessionSeq};
    use dsh_core::session_header::SessionSeedEventState;
    use dsh_prelude::serde_json::json;

    fn event(kind: &str, seq: u64, data: dsh_prelude::serde_json::Value) -> EventEnvelope {
        EventEnvelope {
            kind: kind.into(),
            seq: SessionSeq::try_from(seq).unwrap(),
            time: 10,
            data,
            surface_op: None,
            source_event_seqs: None,
            ignorable: None,
        }
    }

    fn header(id: &str, is_seeded: bool) -> SessionHeader {
        SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: SessionId::from(id),
            created_at: 1,
            is_seeded,
            cwd: None,
            parent_session: None,
            origin: None,
            delegation_depth: None,
            agent_preset: None,
        }
    }

    struct CaptureBackend {
        create_options: std::sync::Mutex<Option<SessionPersistenceCreateOptions>>,
    }

    struct NoopHandle {
        header: SessionHeader,
        inherited: SessionLogOffset,
    }

    #[async_trait::async_trait]
    impl SessionHandle for NoopHandle {
        fn id(&self) -> &SessionId {
            &self.header.id
        }
        fn header(&self) -> &SessionHeader {
            &self.header
        }
        fn inherited_event_count(&self) -> SessionLogOffset {
            self.inherited
        }
        fn access(&self) -> SessionAccess {
            SessionAccess::Write
        }
        async fn read(
            &self,
            _offset: u64,
            _length: Option<usize>,
        ) -> Result<SessionHandleReadResult, SessionPersistenceError> {
            Ok(SessionHandleReadResult {
                event_state: SessionSeedEventState::Frozen,
                events: vec![],
            })
        }
        async fn append(&self, _events: &[EventEnvelope]) -> Result<(), SessionPersistenceError> {
            Ok(())
        }
        async fn flush(&self) -> Result<(), SessionPersistenceError> {
            Ok(())
        }
        async fn close(&self) -> Result<(), SessionPersistenceError> {
            Ok(())
        }
    }

    #[async_trait::async_trait]
    impl SessionPersistence for CaptureBackend {
        async fn create(
            &self,
            header: SessionHeader,
            options: SessionPersistenceCreateOptions,
        ) -> Result<Box<dyn SessionHandle>, SessionPersistenceError> {
            let inherited = options.inherited_event_count.unwrap_or_default();
            *self.create_options.lock().unwrap() = Some(options);
            Ok(Box::new(NoopHandle { header, inherited }))
        }
        async fn open(
            &self,
            id: &SessionId,
            _access: SessionAccess,
        ) -> Result<Box<dyn SessionHandle>, SessionPersistenceError> {
            Err(SessionPersistenceError::NotFound {
                session_id: id.clone(),
            })
        }
        async fn flush(&self) -> Result<(), SessionPersistenceError> {
            Ok(())
        }
        async fn stat(
            &self,
            _id: &SessionId,
        ) -> Result<Option<SessionPersistenceSnapshot>, SessionPersistenceError> {
            Ok(None)
        }
        async fn list(&self) -> Result<Vec<SessionPersistenceSnapshot>, SessionPersistenceError> {
            Ok(vec![])
        }
    }

    #[dsh_prelude::tokio::test]
    async fn create_with_seed_stores_constructor_canonical_fork_record() {
        let backend = Arc::new(CaptureBackend {
            create_options: std::sync::Mutex::new(None),
        });
        let runtime = SessionPersistenceRuntime::new(backend.clone());
        let seed = vec![
            event("turn/start", 0, json!({ "turn": 1 })),
            event(
                "turn/end",
                1,
                json!({ "turn": 1, "reason": { "kind": "completed" } }),
            ),
        ];
        let inherited = SessionLogOffset::try_from(2).unwrap();
        let session = runtime
            .create_session_with_seed(
                header("child", true),
                seed,
                Some(inherited),
                Some(ParentForkSource {
                    session_id: SessionId::from("parent"),
                    end_seq: inherited,
                    // Oracle callers do not trust this caller-owned seed copy;
                    // the runtime must replace it with the post-constructor
                    // snapshot before handing the fork transaction to storage.
                    events: vec![],
                }),
            )
            .await
            .unwrap();

        assert_eq!(session.len(), 3);
        assert_eq!(session.events()[2].kind, "session/end-seed");
        assert_eq!(session.events()[2].data, json!({ "inherited": true }));
        let captured = backend
            .create_options
            .lock()
            .unwrap()
            .clone()
            .expect("create options captured");
        let parent_source = captured.parent_source.expect("fork source captured");
        assert_eq!(parent_source.events, session.events());
        assert_eq!(parent_source.end_seq, inherited);
        runtime.close_all().await.unwrap();
    }
}
