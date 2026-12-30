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
    LiveSession, OpenTurnCloseCause, SessionEventInput, SessionEventPublication,
    SessionRuntimeError, SessionStore, open_turn_closers,
};
use dsh_prelude::tokio::sync::{mpsc, oneshot};
use dsh_session_session_projection::integration::SessionProjectionRuntime;

use crate::{
    ClosedLog, ParentForkSource, SessionAccess, SessionHandle, SessionPersistence,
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
    Close {
        capture_log: bool,
        reply: oneshot::Sender<Result<Option<ClosedLog>, String>>,
    },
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

/// First wait after a failed background write, and the longest one.
const WRITE_RETRY_FIRST: std::time::Duration = std::time::Duration::from_secs(1);
const WRITE_RETRY_LONGEST: std::time::Duration = std::time::Duration::from_secs(60);

/// When a session's background writes may run: at once while they succeed,
/// after a growing wait while they fail, such as on a full disk.
#[derive(Default)]
struct BackgroundWrites {
    /// The last wait and when it ends; `None` while writes succeed.
    failing: Option<(std::time::Duration, dsh_prelude::tokio::time::Instant)>,
}

impl BackgroundWrites {
    fn due(&self) -> bool {
        self.failing
            .is_none_or(|(_, retry_at)| dsh_prelude::tokio::time::Instant::now() >= retry_at)
    }

    fn settle(&mut self, session: &LiveSession, result: Result<(), String>) {
        match result {
            Ok(()) => {
                if self.failing.take().is_some() {
                    dsh_prelude::tracing::info!("saving chat \"{}\" works again", session.id());
                }
            }
            Err(error) => {
                let wait = self
                    .failing
                    .map_or(WRITE_RETRY_FIRST, |(last, _)| (last * 2).min(WRITE_RETRY_LONGEST));
                dsh_prelude::tracing::warn!(
                    "saving chat \"{}\" failed; its new events stay in memory and are retried in {} s: {error}",
                    session.id(),
                    wait.as_secs()
                );
                self.failing = Some((wait, dsh_prelude::tokio::time::Instant::now() + wait));
            }
        }
    }
}

/// Serialize one session's write-behind stream. `session/event` notifications
/// are deliberately coalesced in a bounded control queue: a full queue already
/// contains a notification that will drain through the live log's current end,
/// so no event payload is copied into an unbounded mailbox. A failed append is
/// logged and retried from the last durable prefix, less often each time it
/// fails again; explicit flush/close retries at once and reports the failure.
async fn attachment_worker(
    session: LiveSession,
    initial_event_count: usize,
    mut handle: Box<dyn SessionHandle>,
    mut receiver: mpsc::Receiver<QueueItem>,
    closed: Arc<AtomicBool>,
) {
    let mut next_seq = initial_event_count as u64;
    let mut writes = BackgroundWrites::default();
    let mut interval =
        dsh_prelude::tokio::time::interval(dsh_prelude::tokio::time::Duration::from_millis(200));
    interval.set_missed_tick_behavior(dsh_prelude::tokio::time::MissedTickBehavior::Delay);
    loop {
        dsh_prelude::tokio::select! {
            _ = interval.tick() => {
                if writes.due() {
                    let result = drain_current(&session, &mut handle, &mut next_seq).await;
                    writes.settle(&session, result);
                }
            }
            item = receiver.recv() => {
                let Some(item) = item else { break };
                match item {
                    QueueItem::Notify => {
                        if writes.due() {
                            let result = drain_current(&session, &mut handle, &mut next_seq).await;
                            writes.settle(&session, result);
                        }
                    }
                    QueueItem::Flush(reply) => {
                        let drain = drain_current(&session, &mut handle, &mut next_seq).await;
                        writes.settle(&session, drain.clone());
                        let result = match drain {
                            Ok(()) => handle.flush().await.map_err(|error| error.to_string()),
                            Err(error) => Err(error),
                        };
                        let _ = reply.send(result);
                    }
                    QueueItem::Close { capture_log, reply } => {
                        let drain = drain_current(&session, &mut handle, &mut next_seq).await;
                        let close = if capture_log && drain.is_ok() {
                            handle.close_with_log().await
                        } else {
                            handle.close().await.map(|()| None)
                        };
                        let result = drain.and(close.map_err(|error| error.to_string()));
                        closed.store(true, Ordering::SeqCst);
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
    /// Whether the worker ended because somebody closed the Session.
    closed: Arc<AtomicBool>,
}

impl Attachment {
    fn notify(&self) {
        let _ = self.queue.try_send(QueueItem::Notify);
    }

    async fn flush(&self) -> IoResult<Result<(), String>> {
        self.request(QueueItem::Flush).await
            .ok_or_else(|| SessionPersistenceRuntimeError::WorkerClosed(self.session.id()))
    }

    async fn close(&self, capture_log: bool) -> IoResult<Result<Option<ClosedLog>, String>> {
        let answer = self.request(|reply| QueueItem::Close { capture_log, reply }).await;
        match answer {
            Some(result) => Ok(result),
            // Another closer was first and got the answer.
            None if self.closed.load(Ordering::SeqCst) => Ok(Ok(None)),
            None => Err(SessionPersistenceRuntimeError::WorkerClosed(self.session.id())),
        }
    }

    async fn request<T>(
        &self,
        item: impl FnOnce(oneshot::Sender<Result<T, String>>) -> QueueItem,
    ) -> Option<Result<T, String>> {
        let (reply, wait) = oneshot::channel();
        self.queue.send(item(reply)).await.ok()?;
        self.answer(wait).await
    }

    /// The worker's answer, or `None` when it ended without one. A request sent
    /// while the worker ends can stay in the queue, unanswered, for as long as
    /// this attachment exists.
    async fn answer<T>(&self, mut wait: oneshot::Receiver<Result<T, String>>) -> Option<Result<T, String>> {
        dsh_prelude::tokio::select! {
            answer = &mut wait => answer.ok(),
            // The worker answers before it lets go of the queue.
            () = self.queue.closed() => wait.try_recv().ok(),
        }
    }
}

struct RuntimeInner {
    backend: Arc<dyn SessionPersistence>,
    sessions: SessionStore,
    agents: LiveAgentRegistry,
    attachments: Mutex<HashMap<SessionId, Arc<Attachment>>>,
    /// Writer closes in flight per Session and the signal raised when the
    /// last one ends; a resume of that Session waits for them.
    closing: Mutex<HashMap<SessionId, (usize, Arc<dsh_prelude::tokio::sync::Notify>)>>,
    projections: Mutex<Option<Arc<SessionProjectionRuntime>>>,
    event_plane_integrated: AtomicBool,
    created: std::sync::OnceLock<CreatedHook>,
    closed: std::sync::OnceLock<ClosedHook>,
    /// The runtime of a Host that builds its own owner over these stores.
    /// Held weakly: the Host outlives neither its profile nor this link.
    host: Mutex<std::sync::Weak<RuntimeInner>>,
    flushing: Mutex<Option<FlushHook>>,
}

/// Work that joins every durability barrier of a Session. It answers whether
/// anything took part; an error fails the flush, as a listener of the
/// original's `session/flush` does.
pub type FlushHook = Arc<
    dyn Fn(SessionId) -> dsh_prelude::futures::future::BoxFuture<'static, Result<bool, String>> + Send + Sync,
>;

/// Work that finishes before a new Session can take its first turn.
pub type CreatedHook =
    Box<dyn Fn(SessionHeader) -> dsh_prelude::futures::future::BoxFuture<'static, ()> + Send + Sync>;

/// Work for a Session whose log was just closed and holds all its events. Its
/// projections are still attached. The optional log identity precedes release
/// of the write lease. This runtime waits for the hook before resuming the Session.
pub type ClosedHook = Box<dyn Fn(&LiveSession, Option<&ClosedLog>) + Send + Sync>;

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
            closing: Mutex::new(HashMap::new()),
            projections: Mutex::new(None),
            event_plane_integrated: AtomicBool::new(false),
            created: std::sync::OnceLock::new(),
            closed: std::sync::OnceLock::new(),
            host: Mutex::new(std::sync::Weak::new()),
            flushing: Mutex::new(None),
        });
        let weak = Arc::downgrade(&inner);
        inner.agents.observe_lifecycle(move |agent, edge| {
            if edge != AgentLifecycleEdge::Disposed {
                return;
            }
            let Some(inner) = weak.upgrade() else { return };
            let id = agent.id();
            // Marked before the spawn, so a resume issued right after the
            // disposal already waits for this close.
            let closing = CloseInFlight::begin(&inner, &id);
            dsh_prelude::tokio::spawn(async move {
                let _closing = closing;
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

    /// Name the runtime of a Host that composes its own owner over this
    /// profile's stores. [`Self::flush_session`] then reaches the writer of
    /// a Session the Host holds, so profile plugins see its durability.
    pub fn bind_host(&self, host: &SessionPersistenceRuntime) {
        if Arc::ptr_eq(&self.inner, &host.inner) {
            return;
        }
        *self.inner.host.lock().expect("persistence host poisoned") = Arc::downgrade(&host.inner);
        if let Some(hook) = self.flush_hook() {
            host.on_flush(hook);
        }
    }

    /// Let `hook` join every [`Self::flush_session`] of this owner and of the
    /// Host bound to it.
    pub fn on_flush(&self, hook: FlushHook) {
        let host = self.inner.host.lock().expect("persistence host poisoned").upgrade();
        if let Some(host) = host {
            *host.flushing.lock().expect("flush hook poisoned") = Some(hook.clone());
        }
        *self.inner.flushing.lock().expect("flush hook poisoned") = Some(hook);
    }

    fn flush_hook(&self) -> Option<FlushHook> {
        self.inner.flushing.lock().expect("flush hook poisoned").clone()
    }

    /// The store of the Host named by [`Self::bind_host`], while that Host
    /// lives. Its Sessions are not in this runtime's store when the Host
    /// composes its own, so profile plugins look them up there.
    pub fn host_backend(&self) -> Option<Arc<dyn SessionPersistence>> {
        let host = self
            .inner
            .host
            .lock()
            .expect("persistence host poisoned")
            .upgrade()?;
        Some(host.backend.clone())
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
            if projections.facade_of(&session.id()).is_none() {
                projections.attach_retained(&session);
            }
        }
    }

    /// Whether this runtime holds the writer of the live Session `id`.
    pub fn holds(&self, id: &SessionId) -> bool {
        self.inner
            .attachments
            .lock()
            .expect("persistence attachments poisoned")
            .contains_key(id)
    }

    /// Whether Sessions of this runtime are attached to exactly `projections`.
    pub fn projects_into(&self, projections: &Arc<SessionProjectionRuntime>) -> bool {
        self.inner
            .projections
            .lock()
            .expect("projection slot poisoned")
            .as_ref()
            .is_some_and(|installed| Arc::ptr_eq(installed, projections))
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
        self.inspect_session_with_limit(id, None).await
    }

    /// Read stored metadata without returning a copy of its events. Still uses the ordinary storage read and close.
    pub async fn inspect_session_header(&self, id: &SessionId) -> IoResult<SessionHeader> {
        Ok(self.inspect_session_with_limit(id, Some(0)).await?.meta)
    }

    async fn inspect_session_with_limit(
        &self,
        id: &SessionId,
        limit: Option<usize>,
    ) -> IoResult<crate::SessionInspection> {
        let handle = self.inner.backend.open(id, SessionAccess::Read).await?;
        let meta = handle.header().clone();
        let inherited_event_count = handle.inherited_event_count();
        let read = handle.read(0, limit).await;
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
        let closed = Arc::new(AtomicBool::new(false));
        dsh_prelude::tokio::spawn(attachment_worker(
            session.clone(),
            initial_event_count,
            handle,
            receiver,
            closed.clone(),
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
            closed,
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

    fn append_end_seed(
        session: &LiveSession,
        data: serde_json::Value,
    ) -> Result<(), SessionRuntimeError> {
        session
            .append(SessionEventInput {
                kind: "session/end-seed".into(),
                data,
                surface_op: None,
                source_event_seqs: None,
                ignorable: None,
                time: None,
            })
            .map(|_| ())
    }

    fn append_create_end_seed_if_needed(session: &LiveSession) -> Result<(), SessionRuntimeError> {
        let events = session.events();
        if session.header().is_seeded {
            let cut = session.inherited_event_count().get() as usize;
            let inherited_marker = events.get(cut).is_some_and(|event| {
                event.kind == "session/end-seed"
                    && event.data.get("inherited") == Some(&serde_json::json!(true))
            });
            return if inherited_marker {
                Ok(())
            } else {
                Self::append_end_seed(session, serde_json::json!({ "inherited": true }))
            };
        }
        // A Session created without a seed log carries no marker. The oracle's
        // constructor marks only an explicit seed, so a fresh Session's log is
        // empty and its marker arrives with the first resume instead.
        if events.is_empty() {
            return Ok(());
        }
        if events
            .last()
            .is_some_and(|event| event.kind == "session/end-seed")
        {
            return Ok(());
        }
        Self::append_end_seed(session, serde_json::json!({}))
    }

    fn append_resume_end_seed_if_needed(session: &LiveSession) -> Result<(), SessionRuntimeError> {
        if session.read_events(|events| events.last().is_some_and(|event| event.kind == "session/end-seed")) {
            return Ok(());
        }
        Self::append_end_seed(session, serde_json::json!({}))
    }

    /// Run `hook` for every Session this runtime creates: fresh, forked and
    /// subagent ones, but not resumed ones. Only the first hook is kept.
    pub fn on_created(&self, hook: CreatedHook) {
        let _ = self.inner.created.set(hook);
    }

    /// Run `hook` for every Session this runtime closes without an error. Only
    /// the first hook is kept.
    pub fn on_closed(&self, hook: ClosedHook) {
        let _ = self.inner.closed.set(hook);
    }

    async fn notify_created(&self, session: &LiveSession) {
        if let Some(hook) = self.inner.created.get() {
            hook(session.header()).await;
        }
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
        let session = self.inner.sessions.prepare(header.clone(), seed_events)?;
        session.mark_new_fork();
        let initial_count = session.len();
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
        if let Err(error) = Self::append_create_end_seed_if_needed(&session) {
            let _ = self.inner.sessions.remove(&session.id());
            self.detach_projections(&session.id());
            self.detach_without_close(&attachment);
            return Err(error.into());
        }
        self.notify_created(&session).await;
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
        self.notify_created(&child).await;
        Ok(child)
    }

    /// Cold-load a durable Session under write ownership, repair an interrupted
    /// tail through the same writer, materialize the exact LiveSession, and
    /// publish it for agent activation.
    pub async fn resume_session(&self, id: &SessionId) -> IoResult<LiveSession> {
        // A close in flight still holds the writer and the store entry.
        wait_for_closes(&self.inner, id).await;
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
            let session = self
                .inner
                .sessions
                .prepare(handle.header().clone(), events)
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
        if let Err(error) = crate::off_worker(|| Self::append_resume_end_seed_if_needed(&session)) {
            let _ = self.inner.sessions.remove(&session.id());
            self.detach_projections(&session.id());
            self.detach_without_close(&attachment);
            return Err(error.into());
        }
        Ok(session)
    }

    /// Wait until no writer close of `id` is in flight. A Session found
    /// materialized while one runs is being torn down and must not be reused.
    pub async fn wait_for_closes(&self, id: &SessionId) {
        wait_for_closes(&self.inner, id).await;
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

    /// Await the exact session's durability barrier, through a bound Host's
    /// writer when that Host holds it. Returns false when the
    /// session has no persistence writer, matching the oracle's participation
    /// signal rather than silently pretending durability.
    pub async fn flush_session(&self, session: &LiveSession) -> IoResult<bool> {
        let id = session.id();
        let joined = async {
            match self.flush_hook() {
                Some(hook) => hook(id.clone()).await,
                None => Ok(false),
            }
        };
        let (written, joined) = dsh_prelude::futures::join!(self.write_session(&id), joined);
        let written = written?;
        let joined = joined.map_err(SessionPersistenceRuntimeError::Join)?;
        Ok(written || joined)
    }

    async fn write_session(&self, id: &SessionId) -> IoResult<bool> {
        let attachment = self.attachment(id).or_else(|| {
            let host = self
                .inner
                .host
                .lock()
                .expect("persistence host poisoned")
                .upgrade()?;
            SessionPersistenceRuntime { inner: host }.attachment(id)
        });
        let Some(attachment) = attachment else {
            return Ok(false);
        };
        let result = attachment.flush().await?;
        result.map_err(|message| SessionPersistenceRuntimeError::Join(message))?;
        Ok(true)
    }

    fn attachment(&self, id: &SessionId) -> Option<Arc<Attachment>> {
        self.inner
            .attachments
            .lock()
            .expect("persistence attachments poisoned")
            .get(id)
            .cloned()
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
            match attachment.flush().await {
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
        let _closing = CloseInFlight::begin(&self.inner, id);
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
            let _closing = CloseInFlight::begin(&self.inner, &id);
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

/// One writer close of a Session in flight; dropping it ends the close and
/// wakes resumes waiting for the Session.
struct CloseInFlight {
    inner: Arc<RuntimeInner>,
    id: SessionId,
}

impl CloseInFlight {
    fn begin(inner: &Arc<RuntimeInner>, id: &SessionId) -> Self {
        inner
            .closing
            .lock()
            .expect("closing sessions poisoned")
            .entry(id.clone())
            .or_insert_with(|| (0, Arc::new(dsh_prelude::tokio::sync::Notify::new())))
            .0 += 1;
        Self {
            inner: inner.clone(),
            id: id.clone(),
        }
    }
}

impl Drop for CloseInFlight {
    fn drop(&mut self) {
        let mut closing = self.inner.closing.lock().expect("closing sessions poisoned");
        let Some((count, _)) = closing.get_mut(&self.id) else {
            return;
        };
        *count -= 1;
        if *count == 0
            && let Some((_, done)) = closing.remove(&self.id)
        {
            done.notify_waiters();
        }
    }
}

async fn wait_for_closes(inner: &Arc<RuntimeInner>, id: &SessionId) {
    loop {
        let Some(done) = inner
            .closing
            .lock()
            .expect("closing sessions poisoned")
            .get(id)
            .map(|(_, done)| done.clone())
        else {
            return;
        };
        let notified = done.notified();
        dsh_prelude::tokio::pin!(notified);
        // Registered before the re-check, so a close ending in between still wakes it.
        notified.as_mut().enable();
        if !inner
            .closing
            .lock()
            .expect("closing sessions poisoned")
            .contains_key(id)
        {
            return;
        }
        notified.await;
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
    let hook = inner.closed.get();
    let result = attachment.close(hook.is_some()).await?;
    // The flush above yields; if the Session was reopened meanwhile, a newer
    // attachment owns this id and its live state and projections must stay.
    let still_ours = {
        let mut attachments = inner
            .attachments
            .lock()
            .expect("persistence attachments poisoned");
        let ours = attachments
            .get(id)
            .is_some_and(|current| current.queue.same_channel(&attachment.queue));
        if ours {
            attachments.remove(id);
        }
        ours
    };
    if !still_ours {
        return result.map(|_| ()).map_err(SessionPersistenceRuntimeError::Join);
    }
    if let (Some(hook), Ok(log)) = (hook, &result) {
        hook(&attachment.session, log.as_ref());
    }
    inner.sessions.remove(id);
    if let Some(projections) = inner
        .projections
        .lock()
        .expect("projection slot poisoned")
        .clone()
    {
        projections.detach(id);
    }
    result.map(|_| ()).map_err(SessionPersistenceRuntimeError::Join)
}

/// Install one persistence backend and its lifecycle owner in a Cordis context.
///
/// The service value mirrors the oracle's `sessionPersistence` contract; the
/// explicit runtime owner is additionally published for native Rust Hosts that
/// need materialization/resume/flush ownership. Both values are removed by the
/// activation teardown, whose first effect closes all open writers.
///
/// A `sessionProjectionRuntime` the context already provides is installed here;
/// its plugin installs itself when it mounts second.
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
    if let Some(projections) = ctx.get::<SessionProjectionRuntime>("sessionProjectionRuntime") {
        runtime.install_projection_runtime(projections);
    }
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
                // A Host's runtime can share this Session store. It detaches
                // the Sessions whose writers it holds.
                if let Some(attachment) = attachment {
                    // An observer of an agent's disposal may remove the Session
                    // before the runtime's own close gets here. A resume waits
                    // for this close too.
                    let closing = CloseInFlight::begin(&dispose_runtime.inner, &session.id());
                    dsh_prelude::tokio::spawn(async move {
                        let _closing = closing;
                        let _ = attachment.close(false).await;
                    });
                    dispose_runtime.detach_projections(&session.id());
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
    use crate::SessionHandleReadResult;
    use dsh_core::events::SESSION_FORMAT_VERSION;
    use dsh_core::ids::SessionLogOffset;
    use dsh_prelude::{async_trait, tokio};

    /// Refuses its first `failures` appends, as a full disk does.
    struct Disk {
        header: SessionHeader,
        failures: Mutex<usize>,
        saved: Arc<Mutex<Vec<u64>>>,
    }

    #[async_trait]
    impl SessionHandle for Disk {
        fn id(&self) -> &SessionId {
            &self.header.id
        }
        fn header(&self) -> &SessionHeader {
            &self.header
        }
        fn inherited_event_count(&self) -> SessionLogOffset {
            unimplemented!()
        }
        fn access(&self) -> SessionAccess {
            unimplemented!()
        }
        async fn read(&self, _: u64, _: Option<usize>) -> Result<SessionHandleReadResult, SessionPersistenceError> {
            unimplemented!()
        }
        async fn append(&self, events: &[EventEnvelope]) -> Result<(), SessionPersistenceError> {
            let mut failures = self.failures.lock().unwrap();
            if *failures > 0 {
                *failures -= 1;
                return Err(SessionPersistenceError::NotFound { session_id: self.header.id.clone() });
            }
            self.saved.lock().unwrap().extend(events.iter().map(|event| event.seq.get()));
            Ok(())
        }
        async fn flush(&self) -> Result<(), SessionPersistenceError> {
            Ok(())
        }
        async fn close(&self) -> Result<(), SessionPersistenceError> {
            Ok(())
        }
    }

    fn header() -> SessionHeader {
        SessionHeader {
            version: SESSION_FORMAT_VERSION,
            id: "full-disk".into(),
            created_at: 1_700_000_000_000,
            is_seeded: false,
            cwd: None,
            parent_session: None,
            origin: None,
            delegation_depth: Some(0),
            agent_preset: None,
        }
    }

    #[tokio::test]
    async fn a_second_closer_of_a_session_is_told_that_it_is_closed() {
        let session = LiveSession::new(header(), vec![]).unwrap();
        let attach = || {
            let (queue, receiver) = mpsc::channel(4);
            let disk = Disk { header: header(), failures: Mutex::new(0), saved: Arc::default() };
            let closed = Arc::new(AtomicBool::new(false));
            let worker = attachment_worker(session.clone(), 0, Box::new(disk), receiver, closed.clone());
            let worker = dsh_prelude::tokio::spawn(worker);
            (Attachment { session: session.clone(), observer_id: None, queue, closed }, worker)
        };
        let (attachment, worker) = attach();
        let (first, second) = dsh_prelude::tokio::join!(attachment.close(false), attachment.close(false));
        assert!(matches!((first.unwrap(), second.unwrap()), (Ok(None), Ok(None))));
        worker.await.unwrap();
        assert!(matches!(attachment.close(false).await.unwrap(), Ok(None)));
        assert!(attachment.flush().await.is_err(), "nothing can be written any more");

        let (attachment, worker) = attach();
        worker.abort();
        assert!(worker.await.unwrap_err().is_cancelled());
        assert!(attachment.close(false).await.is_err(), "nobody closed it");
    }

    #[tokio::test]
    async fn a_close_sent_while_the_worker_ends_does_not_wait_forever() {
        let session = LiveSession::new(header(), vec![]).unwrap();
        let (queue, receiver) = mpsc::channel(4);
        let disk = Disk { header: header(), failures: Mutex::new(0), saved: Arc::default() };
        let closed = Arc::new(AtomicBool::new(false));
        let worker = attachment_worker(session.clone(), 0, Box::new(disk), receiver, closed.clone());
        let worker = tokio::spawn(worker);
        let attachment = Attachment { session, observer_id: None, queue, closed };
        // The second closer has its place in the queue but has not used it yet.
        let place = attachment.queue.reserve().await.unwrap();
        assert!(matches!(attachment.close(false).await.unwrap(), Ok(None)));
        worker.await.unwrap();
        let (reply, wait) = oneshot::channel();
        place.send(QueueItem::Close { capture_log: false, reply });
        let answer = tokio::time::timeout(std::time::Duration::from_secs(5), attachment.answer(wait));
        assert!(answer.await.expect("the closer goes on").is_none());
    }

    #[tokio::test]
    async fn events_a_failed_write_left_behind_are_saved_later_without_a_flush() {
        let session = LiveSession::new(header(), vec![]).unwrap();
        let saved = Arc::new(Mutex::new(Vec::new()));
        let disk = Disk { header: header(), failures: Mutex::new(1), saved: saved.clone() };
        for _ in 0..2 {
            dsh_core_session::units::u023a::append_plugin_record(&session, "plugin:test", dsh_prelude::serde_json::json!({}))
                .unwrap();
        }
        let (sender, receiver) = mpsc::channel(4);
        let worker = dsh_prelude::tokio::spawn(attachment_worker(session, 0, Box::new(disk), receiver, Arc::default()));
        dsh_prelude::tokio::time::timeout(std::time::Duration::from_secs(10), async {
            while saved.lock().unwrap().len() < 2 {
                dsh_prelude::tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the write is tried again");
        assert_eq!(*saved.lock().unwrap(), [0, 1]);
        drop(sender);
        worker.await.unwrap();
    }
}
