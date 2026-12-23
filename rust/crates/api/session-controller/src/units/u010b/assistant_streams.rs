//! Assistant stream baselines and per-connection subscriptions.

use crate::units::u002::assistant_stream::{
    AssistantStreamAccumulator as CompactStreamAccumulator, TimedStreamChunk,
};
use crate::units::u003::remote::CancelToken;
use crate::units::u003::wire::{
    AssistantCommitEventType, AssistantStreamOutcome, LlmAttemptId, RemoteFailure,
    SessionAssistantStreamAttempt, SessionAssistantStreamBaseline, SessionAssistantStreamFrame,
    SessionId,
};
use dsh_core_agent_loop::{AssistantEventType, AssistantFrame, AssistantSettlement};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::{Mutex as AsyncMutex, mpsc};

#[derive(Debug)]
struct MutableAttempt {
    attempt_id: LlmAttemptId,
    started_after_seq: i64,
    turn: u32,
    step: u32,
    stream: CompactStreamAccumulator,
    next_index: u64,
}

/// Folds dense Agent frames and materializes one shared immutable reconnect
/// baseline per accepted revision.
#[derive(Debug, Default)]
pub struct SessionAssistantStreamAccumulator {
    active_attempt: Option<MutableAttempt>,
    revision: u64,
    snapshot_value: Option<SessionAssistantStreamBaseline>,
}

impl SessionAssistantStreamAccumulator {
    /// Fold one trusted frame from the current attached Agent lifecycle.
    pub fn accept(&mut self, frame: &SessionAssistantStreamFrame, durable_cursor: i64) {
        let frame_revision = frame_revision(frame);
        if matches!(
            frame,
            SessionAssistantStreamFrame::Start { revision: 1, .. }
        ) && self.revision != 0
        {
            self.active_attempt = None;
            self.revision = 0;
        }
        if frame_revision != self.revision + 1 {
            self.active_attempt = None;
            self.revision = frame_revision;
            self.snapshot_value = None;
            return;
        }
        self.revision = frame_revision;
        match frame {
            SessionAssistantStreamFrame::Start {
                attempt_id,
                turn,
                step,
                ..
            } => {
                self.active_attempt = Some(MutableAttempt {
                    attempt_id: attempt_id.clone(),
                    started_after_seq: durable_cursor,
                    turn: *turn,
                    step: *step,
                    stream: CompactStreamAccumulator::default(),
                    next_index: 0,
                });
            }
            SessionAssistantStreamFrame::Chunk {
                attempt_id,
                index,
                time,
                chunk,
                ..
            } => {
                let valid = self.active_attempt.as_ref().is_some_and(|attempt| {
                    attempt.attempt_id == *attempt_id && attempt.next_index == *index
                });
                if !valid {
                    self.active_attempt = None;
                } else if let Some(attempt) = self.active_attempt.as_mut() {
                    // Frames reaching this fold are trusted Agent lifecycle frames. The
                    // compact accumulator validates their owner chunk shape.
                    let _ = attempt.stream.push(TimedStreamChunk {
                        time: *time,
                        chunk: chunk.clone(),
                    });
                    attempt.next_index += 1;
                }
            }
            SessionAssistantStreamFrame::End { .. } => {
                self.active_attempt = None;
            }
        }
        self.snapshot_value = None;
    }

    /// Read the cached reconnect baseline.
    pub fn snapshot(&mut self) -> SessionAssistantStreamBaseline {
        if let Some(snapshot) = &self.snapshot_value {
            return snapshot.clone();
        }
        let snapshot = SessionAssistantStreamBaseline {
            revision: self.revision,
            active_attempt: self.active_attempt.as_ref().map(|attempt| {
                SessionAssistantStreamAttempt {
                    attempt_id: attempt.attempt_id.clone(),
                    started_after_seq: attempt.started_after_seq,
                    turn: attempt.turn,
                    step: attempt.step,
                    next_index: attempt.next_index,
                    stream: attempt.stream.snapshot(),
                }
            }),
        };
        self.snapshot_value = Some(snapshot.clone());
        snapshot
    }
}

fn frame_revision(frame: &SessionAssistantStreamFrame) -> u64 {
    match frame {
        SessionAssistantStreamFrame::Start { revision, .. }
        | SessionAssistantStreamFrame::Chunk { revision, .. }
        | SessionAssistantStreamFrame::End { revision, .. } => *revision,
    }
}

/// Exact browser wire form of one process-local Agent-loop frame, mirroring
/// the oracle listener's conversion (`chunk` serializes as the raw stream
/// chunk object; `startedAfterSeq` is the durable cursor observed at
/// notification time). `None` only when a chunk payload cannot serialize,
/// which the in-memory chunk model never exhibits.
fn wire_frame(frame: &AssistantFrame, durable_cursor: i64) -> Option<SessionAssistantStreamFrame> {
    match frame {
        AssistantFrame::Start {
            attempt_id,
            revision,
            position,
        } => Some(SessionAssistantStreamFrame::Start {
            attempt_id: LlmAttemptId::new(attempt_id.as_str()),
            revision: *revision,
            started_after_seq: durable_cursor,
            turn: position.turn as u32,
            step: position.step as u32,
        }),
        AssistantFrame::Chunk {
            attempt_id,
            revision,
            index,
            time,
            chunk,
        } => Some(SessionAssistantStreamFrame::Chunk {
            attempt_id: LlmAttemptId::new(attempt_id.as_str()),
            revision: *revision,
            index: *index as u64,
            time: *time,
            chunk: serde_json::to_value(chunk).ok()?,
        }),
        AssistantFrame::End {
            attempt_id,
            revision,
            index,
            outcome,
        } => {
            let outcome = match outcome {
                AssistantSettlement::Committed { event_type, seq } => {
                    AssistantStreamOutcome::Committed {
                        event_type: match event_type {
                            AssistantEventType::Message => AssistantCommitEventType::Message,
                            AssistantEventType::Attempt => AssistantCommitEventType::Attempt,
                        },
                        seq: seq.get() as i64,
                    }
                }
                AssistantSettlement::Abandoned => AssistantStreamOutcome::Abandoned,
            };
            Some(SessionAssistantStreamFrame::End {
                attempt_id: LlmAttemptId::new(attempt_id.as_str()),
                revision: *revision,
                index: *index as u64,
                outcome,
            })
        }
    }
}

/// An assistant notification emitted to one Web follower.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "assistant-stream")]
pub struct AssistantEntry {
    pub frame: SessionAssistantStreamFrame,
    /// The durable event this frame directly follows, `-1` before the first:
    /// the settlement for the end of an attempt, else the newest one when the
    /// frame was produced. Joins the frames with the committed events.
    #[serde(skip)]
    pub after_seq: i64,
}

/// Raw notification plus its connection-local arrival position.
#[derive(Clone, Debug)]
pub struct AssistantItem {
    pub frame: SessionAssistantStreamFrame,
    pub ordinal: u64,
    /// See [`AssistantEntry::after_seq`].
    pub after_seq: i64,
}

struct ListenerState {
    session_id: SessionId,
    ordinal: AtomicU64,
    cut: AtomicU64,
    disposed: AtomicBool,
}

// The receiver must not keep its own channel open after unregistration.
struct Subscription {
    state: Arc<ListenerState>,
    sender: mpsc::UnboundedSender<AssistantItem>,
}

struct HubInner {
    streams: HashMap<SessionId, SessionAssistantStreamAccumulator>,
    listeners: HashMap<u64, Arc<Subscription>>,
    next_listener: u64,
}

/// One accumulator per live Session, shared by every subscription bound to it.
///
/// Host integration feeds `agent/assistant-stream` and `agent/disposed` into
/// this hub. The hub owns the same state the Cordis listeners own in TypeScript.
pub struct SessionAssistantStreamsListener {
    inner: Arc<Mutex<HubInner>>,
}

impl Default for SessionAssistantStreamsListener {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionAssistantStreamsListener {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HubInner {
                streams: HashMap::new(),
                listeners: HashMap::new(),
                next_listener: 0,
            })),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HubInner> {
        self.inner
            .lock()
            .expect("assistant stream hub lock poisoned")
    }

    /// Fold one live Agent-loop frame into the Session accumulator and fan it
    /// out to bound listeners.
    ///
    /// `session_seq` is the live Session's current durable sequence (its log
    /// length, the oracle's `session.seq`). The wire `startedAfterSeq` is
    /// `seq - 1`, or `-1` when the Session is still empty, exactly as the
    /// oracle listener computes it at notification time.
    pub fn accept_agent_frame(
        &self,
        session_id: &SessionId,
        frame: &AssistantFrame,
        session_seq: i64,
    ) {
        let durable_cursor = if session_seq == 0 {
            -1
        } else {
            session_seq - 1
        };
        let Some(wire) = wire_frame(frame, durable_cursor) else {
            return;
        };
        let after_seq = match &wire {
            SessionAssistantStreamFrame::End {
                outcome: AssistantStreamOutcome::Committed { seq, .. },
                ..
            } => *seq,
            _ => durable_cursor,
        };
        let listeners = {
            let mut inner = self.lock();
            inner
                .streams
                .entry(session_id.clone())
                .or_default()
                .accept(&wire, durable_cursor);
            inner
                .listeners
                .values()
                .filter(|listener| listener.state.session_id == *session_id)
                .cloned()
                .collect::<Vec<_>>()
        };
        for listener in listeners {
            if listener.state.disposed.load(Ordering::SeqCst) {
                continue;
            }
            let ordinal = listener.state.ordinal.fetch_add(1, Ordering::SeqCst) + 1;
            let _ = listener.sender.send(AssistantItem {
                frame: wire.clone(),
                ordinal,
                after_seq,
            });
        }
    }

    /// Drop reconnect state for a disposed Agent.
    pub fn dispose_agent(&self, session_id: &SessionId) {
        self.lock().streams.remove(session_id);
    }

    /// Bind one connection to a Session assistant stream.
    pub fn bind(
        self: &Arc<Self>,
        session_id: SessionId,
        signal: CancelToken,
    ) -> Result<AssistantStreamListener, RemoteFailure> {
        signal.throw_if_cancelled()?;
        let (sender, receiver) = mpsc::unbounded_channel();
        let state = Arc::new(ListenerState {
            session_id: session_id.clone(),
            ordinal: AtomicU64::new(0),
            cut: AtomicU64::new(0),
            disposed: AtomicBool::new(false),
        });
        let id = {
            let mut inner = self.lock();
            inner.next_listener += 1;
            let id = inner.next_listener;
            inner.listeners.insert(id, Arc::new(Subscription {
                state: state.clone(),
                sender,
            }));
            id
        };
        // Cancellation removes the registration and wakes downstream consumers by
        // closing their sender, mirroring AbortSignal-owned subscription cleanup.
        let weak_hub = Arc::downgrade(self);
        let weak_state = Arc::downgrade(&state);
        let watcher = tokio::spawn(async move {
            signal.cancelled().await;
            if let Some(state) = weak_state.upgrade() {
                state.disposed.store(true, Ordering::SeqCst);
            }
            if let Some(hub) = weak_hub.upgrade() {
                hub.lock().listeners.remove(&id);
            }
        });
        Ok(AssistantStreamListener {
            id,
            hub: Arc::downgrade(self),
            state,
            receiver: AsyncMutex::new(receiver),
            watcher: watcher.abort_handle(),
        })
    }

    /// Read the current reconnect baseline for one Session.
    pub fn snapshot_for(&self, session_id: &SessionId) -> SessionAssistantStreamBaseline {
        let mut inner = self.lock();
        inner
            .streams
            .get_mut(session_id)
            .map(SessionAssistantStreamAccumulator::snapshot)
            .unwrap_or(SessionAssistantStreamBaseline {
                revision: 0,
                active_attempt: None,
            })
    }

    fn unregister(&self, id: u64) {
        self.lock().listeners.remove(&id);
    }
}

impl Drop for SessionAssistantStreamsListener {
    fn drop(&mut self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.streams.clear();
            inner.listeners.clear();
        }
    }
}

/// Writes assistant notifications into one connection-local stream.
pub struct AssistantStreamListener {
    id: u64,
    hub: Weak<SessionAssistantStreamsListener>,
    state: Arc<ListenerState>,
    receiver: AsyncMutex<mpsc::UnboundedReceiver<AssistantItem>>,
    watcher: tokio::task::AbortHandle,
}

impl AssistantStreamListener {
    /// Read the baseline and local arrival cut captured synchronously together.
    pub fn snapshot(&self) -> (SessionAssistantStreamBaseline, u64) {
        let baseline = self
            .hub
            .upgrade()
            .map(|hub| hub.snapshot_for(&self.state.session_id))
            .unwrap_or(SessionAssistantStreamBaseline {
                revision: 0,
                active_attempt: None,
            });
        (baseline, self.state.ordinal.load(Ordering::SeqCst))
    }

    /// Set the local snapshot cut before queue consumption.
    pub fn set_ordinal_cut(&self, ordinal: u64) {
        self.state.cut.store(ordinal, Ordering::SeqCst);
    }

    /// Consume the next transformed assistant entry. Items at or before the
    /// snapshot cut and every item after disposal are filtered at consumption
    /// time, exactly like the ListenerBuffer transform in the oracle.
    pub async fn next(&self) -> Option<AssistantEntry> {
        loop {
            let item = {
                let mut receiver = self.receiver.lock().await;
                receiver.recv().await
            }?;
            if self.state.disposed.load(Ordering::SeqCst)
                || item.ordinal <= self.state.cut.load(Ordering::SeqCst)
            {
                continue;
            }
            return Some(AssistantEntry { frame: item.frame, after_seq: item.after_seq });
        }
    }

    /// Take the next already-queued assistant entry without waiting, applying
    /// the same snapshot-cut and disposal filters as [`Self::next`].
    pub fn try_next(&self) -> Option<AssistantEntry> {
        let mut receiver = self.receiver.try_lock().ok()?;
        loop {
            let item = receiver.try_recv().ok()?;
            if self.state.disposed.load(Ordering::SeqCst)
                || item.ordinal <= self.state.cut.load(Ordering::SeqCst)
            {
                continue;
            }
            return Some(AssistantEntry { frame: item.frame, after_seq: item.after_seq });
        }
    }

    /// Dispose this listener and its registration.
    pub fn dispose(&self) {
        if self.state.disposed.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(hub) = self.hub.upgrade() {
            hub.unregister(self.id);
        }
        self.watcher.abort();
    }
}

#[cfg(test)]
#[tokio::test(flavor = "current_thread")]
async fn removing_registration_wakes_a_waiting_receiver() {
    let hub = Arc::new(SessionAssistantStreamsListener::new());
    for external in [false, true] {
        let signal = CancelToken::new();
        let listener = hub.bind(SessionId::new("test"), signal.clone()).unwrap();
        let mut pending = Box::pin(listener.next());
        assert!(futures::poll!(&mut pending).is_pending());
        if external {
            signal.cancel();
        } else {
            listener.dispose();
            assert!(!signal.is_cancelled());
        }
        assert!(tokio::time::timeout(std::time::Duration::from_secs(1), pending)
            .await
            .expect("registration removal must close the sender")
            .is_none());
        assert!(hub.lock().listeners.is_empty());
    }
}

#[cfg(test)]
#[tokio::test(flavor = "current_thread")]
async fn dropping_unpolled_subscriptions_releases_their_watchers() {
    let hub = Arc::new(SessionAssistantStreamsListener::new());
    let signal = CancelToken::new();
    let mut watchers = Vec::new();
    for _ in 0..128 {
        let listener = hub.bind(SessionId::new("test"), signal.clone()).unwrap();
        watchers.push(listener.watcher.clone());
    }
    tokio::time::timeout(std::time::Duration::from_secs(1), async {
        while watchers.iter().any(|task| !task.is_finished()) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(Arc::weak_count(&hub), 0);
    assert!(hub.lock().listeners.is_empty());
    assert!(!signal.is_cancelled());
}

impl Drop for AssistantStreamListener {
    fn drop(&mut self) {
        self.dispose();
    }
}
