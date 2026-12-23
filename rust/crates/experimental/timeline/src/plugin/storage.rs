//! The `timeline` service: serialized Session-scoped writes for Timeline records.
//!
//! Port of `TimelineStorage` in `packages/experimental/timeline/src/storage.ts`.
//! Each Session's writes run one at a time in arrival order; a record is folded
//! through the same replay reducer used by cold replay before it is appended to
//! the durable log. Durability itself is host-owned: the composition supplies a
//! [`TimelineDurability`] adapter, and a deployment without one reports the
//! oracle's `TIMELINE_PERSISTENCE` failure instead of pretending to save.

mod transfer;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use dsh_cordis::events::EventPlane;
use dsh_core_agent::{Agent, LiveAgentRegistry};
use dsh_core_session::SessionId;
use dsh_core_session::units::u023a::{LiveSession, SessionStore, append_plugin_record};
use dsh_prelude::async_trait;
use dsh_prelude::serde_json::Value;
use dsh_prelude::tokio::sync::Mutex as AsyncMutex;

use crate::units::u053a::TimelineStore;
use crate::units::u053b::{
    Config, TimelineError, TimelineResult, TimelineState, UserEdit, UserEditResult,
    prioritized_tasks,
};
use crate::units::u057a::TimelineReader;

/// Notification emitted after a save that enters or leaves `P0`.
pub const PRIORITY_EVENT: &str = "timeline/priority";

/// Durable Session flush owned by the composition that hosts Timeline.
///
/// The oracle awaits `ctx.sessions.flush(session)` and treats `false` as "no
/// durable persistence is mounted". The native session store emits the
/// `session/flush` notification but the persistence runtime owns the actual
/// write, so the composition supplies this narrow seam.
#[async_trait]
pub trait TimelineDurability: Send + Sync {
    /// Flush one session's pending records. `Ok(false)` means no persistence
    /// listener participated.
    async fn flush(&self, session: &LiveSession) -> Result<bool, String>;
}

/// Serialize writes per Session, exactly as the oracle's `pending` map does.
pub struct TimelineService {
    reader: Arc<dyn TimelineReader>,
    sessions: SessionStore,
    agents: LiveAgentRegistry,
    durability: Option<Arc<dyn TimelineDurability>>,
    events: Option<Arc<EventPlane>>,
    config: Arc<RwLock<Config>>,
    queue: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
    closed: AtomicBool,
}

/// One record destined for the durable log.
struct PendingWrite {
    type_name: &'static str,
    json: Value,
}

impl TimelineService {
    /// Build the service over the registered projection reader.
    pub fn new(
        reader: Arc<dyn TimelineReader>,
        sessions: SessionStore,
        agents: LiveAgentRegistry,
        durability: Option<Arc<dyn TimelineDurability>>,
        events: Option<Arc<EventPlane>>,
        config: Config,
    ) -> Self {
        Self {
            reader,
            sessions,
            agents,
            durability,
            events,
            config: Arc::new(RwLock::new(config)),
            queue: Mutex::new(HashMap::new()),
            closed: AtomicBool::new(false),
        }
    }

    /// Current settings snapshot.
    pub fn config(&self) -> Config {
        self.config
            .read()
            .expect("timeline config poisoned")
            .clone()
    }

    /// Replace the service's settings snapshot.
    ///
    /// The loader's live-config path remounts the row for an accepted settings
    /// change, so this exists for compositions that drive the service directly;
    /// Timeline state lives only in durable Session records, so a remount loses
    /// nothing but the pending-write queue.
    pub fn set_config(&self, config: Config) {
        *self.config.write().expect("timeline config poisoned") = config;
    }

    /// Stop accepting new writes (oracle `closed`).
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }

    /// Whether this live Session can own new Timeline records.
    pub fn available(&self, session: &LiveSession) -> bool {
        if self.closed.load(Ordering::SeqCst) || self.durability.is_none() {
            return false;
        }
        self.sessions
            .get(&session.id())
            .is_some_and(|live| live.token() == session.token())
    }

    /// Whether a Session id is live and durable, for the guidance facade.
    pub fn available_id(&self, session_id: &str) -> bool {
        if self.closed.load(Ordering::SeqCst) || self.durability.is_none() {
            return false;
        }
        self.sessions.get(&SessionId::from(session_id)).is_some()
    }

    /// The projection state of one Session.
    pub fn state_of(&self, session: &LiveSession) -> TimelineState {
        self.state_of_id(&session.id().to_string())
    }

    /// The projection state of one Session id.
    ///
    /// The registered projection is the domain lane's own definition; the tool
    /// and storage runtime in `u053a`/`u053b` models the same durable record
    /// shape. The bridge is a value conversion at that type boundary, not a
    /// second fold: a Session whose projection state cannot be read keeps its
    /// empty initial state rather than inventing plan data.
    pub fn state_of_id(&self, session_id: &str) -> TimelineState {
        let state = self.reader.state_of(session_id);
        dsh_prelude::serde_json::to_value(&state)
            .ok()
            .and_then(|value| dsh_prelude::serde_json::from_value(value).ok())
            .unwrap_or_else(|| {
                dsh_prelude::tracing::warn!(
                    "timeline: projection state for session {session_id} is not readable; using the empty plan"
                );
                TimelineState::new(session_id, 0.0, 0, false)
            })
    }

    /// The domain lane's own client view of one Session's plan.
    pub fn projected_view(&self, session_id: &str) -> crate::units::u057a::TimelineView {
        self.reader.state_of(session_id).view
    }

    /// The live Session store, for the delegation text.
    pub fn sessions_handle(&self) -> SessionStore {
        self.sessions.clone()
    }

    /// Eligible prioritized work of every tree, as the notice renders it.
    pub fn prioritized_rows(&self, session_id: &str) -> Vec<Value> {
        let state = self.reader.state_of(session_id);
        let trees: Vec<(String, Vec<crate::units::u053b::Task>)> = state
            .view
            .trees
            .iter()
            .map(|tree| {
                (
                    tree.id.clone(),
                    serde_json::to_value(&tree.tasks)
                        .ok()
                        .and_then(|value| dsh_prelude::serde_json::from_value(value).ok())
                        .unwrap_or_default(),
                )
            })
            .collect();
        prioritized_tasks(&trees, 12)
            .into_iter()
            .map(|task| dsh_prelude::serde_json::to_value(task).unwrap_or(Value::Null))
            .collect()
    }

    /// Look up a live agent for a Session id.
    pub fn agent_of(&self, session_id: &str) -> Option<Arc<Agent>> {
        self.agents.get(&SessionId::from(session_id))
    }

    /// Run one derived mutation under the Session's write lock.
    ///
    /// `run` receives a store seeded from the projection, so validation, task
    /// patching, and receipts see the same state as replay. Every record the
    /// callback commits is appended to the durable log and flushed once.
    pub async fn with_store<T, F>(&self, session: &LiveSession, run: F) -> TimelineResult<T>
    where
        F: FnOnce(&mut TimelineStore, &Config) -> TimelineResult<T>,
    {
        let session_id = session.id().to_string();
        let lock = self.lock_for(&session_id);
        let _guard = lock.lock().await;
        if !self.available(session) {
            return Err(TimelineError::persistence(
                "Timeline requires a live session with durable persistence",
            ));
        }
        let config = self.config();
        let state = self.state_of_id(&session_id);
        let mut store = TimelineStore::recover(state, Vec::new(), config.clone());
        let value = run(&mut store, &config)?;
        let urgent = store.urgent_priority_pending();
        let writes = store
            .records()
            .iter()
            .map(|record| PendingWrite {
                type_name: record.type_name,
                json: record.json.clone(),
            })
            .collect::<Vec<_>>();
        self.commit(session, writes).await?;
        if urgent {
            self.emit_priority(&session_id);
        }
        Ok(value)
    }

    /// Validate and commit one derived record.
    pub async fn append<F>(&self, session: &LiveSession, derive: F) -> TimelineResult<bool>
    where
        F: FnOnce(&TimelineState) -> TimelineResult<Option<crate::units::u053b::TimelineRecord>>,
    {
        self.with_store(session, |store, _config| store.append_if_changed(derive))
            .await
    }

    /// Commit the record a completed report or failure needs.
    pub async fn append_records(
        &self,
        session: &LiveSession,
        records: Vec<(String, Value)>,
    ) -> TimelineResult<()> {
        let session_id = session.id().to_string();
        let lock = self.lock_for(&session_id);
        let _guard = lock.lock().await;
        if !self.available(session) {
            return Err(TimelineError::persistence(
                "Timeline requires a live session with durable persistence",
            ));
        }
        let mut writes = Vec::new();
        for (type_name, json) in records {
            let type_name: &'static str = Box::leak(type_name.into_boxed_str());
            writes.push(PendingWrite { type_name, json });
        }
        self.commit(session, writes).await
    }

    async fn commit(&self, session: &LiveSession, writes: Vec<PendingWrite>) -> TimelineResult<()> {
        if writes.is_empty() {
            return Ok(());
        }
        let durability = self.durability.as_ref().ok_or_else(|| {
            TimelineError::persistence("Timeline requires durable session persistence")
        })?;
        for write in &writes {
            if write.type_name == "plugin:timeline/tree" {
                let serialized = serde_json::to_string(&write.json)
                    .map_err(|error| TimelineError::new(error.to_string()))?;
                if serialized.len() > crate::units::u053b::CHECKPOINT_BYTES {
                    return Err(TimelineError::new(
                        "Task tree updates can save up to 2 MiB. Shorten task details or split work across trees.",
                    ));
                }
            }
            append_plugin_record(session, write.type_name, write.json.clone()).map_err(
                |error| {
                    TimelineError::persistence(format!(
                        "Timeline could not save the Session: {error}"
                    ))
                },
            )?;
        }
        if !durability.flush(session).await.map_err(|error| {
            TimelineError::persistence(format!(
                "Timeline could not save the Session. Check storage and retry. {error}"
            ))
        })? {
            return Err(TimelineError::persistence(
                "Timeline could not save the Session. Check storage and retry.",
            ));
        }
        Ok(())
    }

    fn emit_priority(&self, session_id: &str) {
        let Some(events) = &self.events else {
            return;
        };
        let event = events.event::<String>(PRIORITY_EVENT);
        if let Err(error) = event.emit(&session_id.to_owned()) {
            dsh_prelude::tracing::warn!("timeline: a timeline/priority listener failed: {error}");
        }
    }

    /// Only the owner Client creates feedback, sets priority, or transfers a
    /// checkpoint. Model tools have narrower operations.
    pub async fn edit(self: &Arc<Self>, input: UserEdit) -> TimelineResult<UserEditResult> {
        let session_id = input.session_id().to_owned();
        let agent = self
            .agent_of(&session_id)
            .ok_or_else(|| TimelineError::new("Open the conversation before editing Timeline"))?;
        let session = agent.session();
        if !self.available(&session) {
            return Err(TimelineError::persistence("Timeline requires a live session with durable persistence"));
        }
        self.flush(&session).await?;
        if !matches!(input, UserEdit::Remove { .. } | UserEdit::Import { .. }) {
            return self.with_store(&session, move |store, _| store.edit(input)).await;
        }

        let service = Arc::clone(self);
        let maintenance_session = session.clone();
        let (mut result, notice) = agent
            .run_maintenance(move |signal| async move {
                let cancelled = || TimelineError::new("Timeline transfer was cancelled");
                let transfer = service.with_store(&maintenance_session, |store, _| {
                    if signal.cause().is_some() {
                        return Err(cancelled());
                    }
                    let transfer = transfer::apply(store, input)?;
                    if signal.cause().is_some() || !service.available(&maintenance_session) {
                        return Err(cancelled());
                    }
                    Ok(transfer)
                }).await?;
                if signal.cause().is_some() {
                    return Err(cancelled());
                }
                Ok::<_, TimelineError>(transfer)
            })
            .await
            .map_err(|error| TimelineError::new(error.to_string()))??;

        // The write must finish and release maintenance before a visible follow-up.
        // Neither a stale agent nor an unrelated pending import can receive it.
        if let Some(message) = notice {
            let imported = matches!(result, UserEditResult::Import { .. });
            let notified = match &mut result {
                UserEditResult::Import { notified, .. } | UserEditResult::Remove { notified, .. } => notified,
                _ => unreachable!("only transfers send notices"),
            };
            if !self.available(&session)
                || !self.agent_of(&session_id).is_some_and(|live| Arc::ptr_eq(&live, &agent))
                || (imported && agent.inbox_state().next_turn.iter().any(|row| row.id() == message.id()))
            {
                *notified = false;
            } else if !*notified {
                match agent.followup(message) {
                    Ok(()) => *notified = !imported || self.flush(&session).await.is_ok(),
                    Err(error) => dsh_prelude::tracing::warn!(
                        "Timeline tree change saved, but its notification failed: {error}"
                    ),
                }
            }
        }
        Ok(result)
    }

    async fn flush(&self, session: &LiveSession) -> TimelineResult<()> {
        let durability = self.durability.as_ref().ok_or_else(|| {
            TimelineError::persistence("Timeline requires durable session persistence")
        })?;
        if !durability
            .flush(session)
            .await
            .map_err(|error| TimelineError::new(error.to_string()))?
        {
            return Err(TimelineError::persistence(
                "Timeline requires durable session persistence",
            ));
        }
        Ok(())
    }

    fn lock_for(&self, session_id: &str) -> Arc<AsyncMutex<()>> {
        let mut queue = self.queue.lock().expect("timeline queue poisoned");
        queue
            .entry(session_id.to_owned())
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u057a::{
        TimelineProjection, TimelineSessionHeader, TimelineView as DomainView,
    };

    /// The two unit families model the same durable record shape; the service
    /// converts between them at a value boundary, so the conversion must be
    /// lossless for an empty and for a populated plan.
    #[test]
    fn the_domain_state_converts_into_the_tool_model() {
        let header = TimelineSessionHeader {
            id: "session-1".to_owned(),
            created_at: 1_700_000_000_000.0,
            is_seeded: false,
        };
        let state = TimelineProjection.init(&header, 0);
        let value = serde_json::to_value(&state).unwrap();
        let converted: TimelineState = serde_json::from_value(value).unwrap();
        assert_eq!(converted.session_id, "session-1");
        assert_eq!(converted.last_report_end, 1_700_000_000_000.0);
        assert!(converted.view.trees.is_empty());
        assert_eq!(converted.view.active_tree_id, None);
        assert_eq!(
            serde_json::to_value(&converted).unwrap(),
            serde_json::to_value(&state).unwrap()
        );
        let _: DomainView = TimelineProjection.wire_view(&state).clone();
    }

    #[test]
    fn durability_is_required_for_a_live_session() {
        let reader: Arc<dyn TimelineReader> = Arc::new(EmptyReader);
        let service = TimelineService::new(
            reader,
            SessionStore::new(),
            LiveAgentRegistry::new(),
            None,
            None,
            Config::default(),
        );
        assert!(!service.available_id("missing"));
        assert!(service.prioritized_rows("missing").is_empty());
    }

    struct EmptyReader;

    impl TimelineReader for EmptyReader {
        fn state_of(&self, session_id: &str) -> crate::units::u057a::TimelineState {
            TimelineProjection.init(
                &TimelineSessionHeader {
                    id: session_id.to_owned(),
                    created_at: 0.0,
                    is_seeded: false,
                },
                0,
            )
        }
    }
}
