use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::feed::SessionReadFollower;
use super::types::{SessionId, SessionReadAction, SessionReadRecord, SessionReadState};

/// Coded failures of the host reading-state service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionStatusError {
    NotFound { session_id: SessionId },
    Unavailable(String),
}

impl std::fmt::Display for SessionStatusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound { .. } => write!(f, "Session no longer exists"),
            Self::Unavailable(_) => write!(
                f,
                "Reading state could not be updated. Try the operation again; reload the page if synchronization is unavailable."
            ),
        }
    }
}

impl std::error::Error for SessionStatusError {}

#[derive(Default)]
struct Inner {
    records: HashMap<SessionId, SessionReadRecord>,
    followers: Vec<SessionReadFollower>,
    closing: bool,
}

impl Inner {
    fn assert_open(&self) -> Result<(), SessionStatusError> {
        if self.closing {
            Err(SessionStatusError::Unavailable("Session status service is closing".to_owned()))
        } else {
            Ok(())
        }
    }

    fn publish(&mut self, session_id: SessionId, record: SessionReadRecord) {
        let state = record.view(session_id);
        self.followers.retain(|follower| !follower.is_closed());
        for follower in &self.followers {
            follower.push_changed(state.clone());
        }
    }
}

/// One live follow generation: a complete filtered baseline plus the ordered
/// queue receiving subsequent whole-record replacements.
pub struct SessionReadFollow {
    pub baseline: Vec<SessionReadState>,
    pub follower: SessionReadFollower,
}

/// Shared host owner of in-memory reading records. History recorded before the
/// service starts is read: only a turn ending while this service runs raises a
/// natural completion reminder.
#[derive(Clone)]
pub struct SessionStatusService {
    inner: Arc<Mutex<Inner>>,
}

impl Default for SessionStatusService {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionStatusService {
    pub fn new() -> Self {
        Self {
            inner: Arc::default(),
        }
    }

    fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().expect("session-status lock poisoned")
    }

    /// Observe a `turn/end` session event. Replayed restored history is not
    /// passed here by the adapter, exactly as in the Cordis event listener.
    pub fn complete_turn(&self, session_id: impl Into<SessionId>, turn: u64, failed: bool) {
        let session_id = session_id.into();
        let mut inner = self.inner();
        if inner.closing {
            return;
        }
        let next = {
            let record = inner.records.entry(session_id.clone()).or_default();
            record.completed_turn = turn;
            record.failed = failed;
            *record
        };
        inner.publish(session_id, next);
    }

    /// Apply an explicit reminder change or automatic read acknowledgement.
    /// `exists` is the controller/persistence existence check supplied by the
    /// adapter so this package does not know either lane's concrete type.
    pub fn mark(
        &self,
        session_id: impl Into<SessionId>,
        action: SessionReadAction,
        exists: impl FnOnce(&SessionId) -> bool,
    ) -> Result<SessionReadState, SessionStatusError> {
        self.inner().assert_open()?;
        let session_id = session_id.into();
        if !exists(&session_id) {
            return Err(SessionStatusError::NotFound {
                session_id: session_id.clone(),
            });
        }
        let mut inner = self.inner();
        inner.assert_open()?;
        let next = {
            let record = inner.records.entry(session_id.clone()).or_default();
            let next = SessionReadRecord {
                completed_turn: record.completed_turn,
                failed: record.failed,
                read_turn: if matches!(action, SessionReadAction::Unread) {
                    record.read_turn
                } else {
                    let through_turn = match action {
                        SessionReadAction::Unread => 0,
                        SessionReadAction::Read { through_turn }
                        | SessionReadAction::Acknowledge { through_turn } => through_turn,
                    };
                    record
                        .read_turn
                        .max(through_turn.min(record.completed_turn))
                },
                manual_unread: match action {
                    SessionReadAction::Unread => true,
                    SessionReadAction::Read { .. } => false,
                    SessionReadAction::Acknowledge { .. } => record.manual_unread,
                },
            };
            *record = next;
            next
        };
        inner.publish(session_id.clone(), next);
        Ok(next.view(session_id))
    }

    /// Start one follow generation at the same publication boundary as its baseline.
    pub fn follow(
        &self,
        allows: impl Fn(&SessionId) -> bool,
    ) -> Result<SessionReadFollow, SessionStatusError> {
        self.follow_at_baseline(allows, || {})
    }

    fn follow_at_baseline(
        &self,
        allows: impl Fn(&SessionId) -> bool,
        after_baseline: impl FnOnce(),
    ) -> Result<SessionReadFollow, SessionStatusError> {
        let follower = SessionReadFollower::new();
        let mut baseline: Vec<_> = {
            let mut inner = self.inner();
            inner.assert_open()?;
            inner.followers.retain(|follower| !follower.is_closed());
            inner.followers.push(follower.clone());
            inner.records.iter().map(|(id, record)| record.view(id.clone())).collect()
        };
        after_baseline();
        baseline.retain(|state| allows(&state.session_id));
        Ok(SessionReadFollow { baseline, follower })
    }

    /// Close every follower and discard in-memory records during service teardown.
    pub fn close(&self) {
        let followers = {
            let mut inner = self.inner();
            inner.closing = true;
            inner.records.clear();
            std::mem::take(&mut inner.followers)
        };
        for follower in followers {
            follower.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::u145c::types::SessionReadFrame;
    use std::{future::{Future as _, poll_fn}, task::Poll};

    #[tokio::test]
    async fn a_turn_completed_after_the_baseline_reaches_the_new_follower() {
        let service = SessionStatusService::new();
        service.complete_turn("s", 1, false);
        let follow = service.follow_at_baseline(|_| true, || service.complete_turn("s", 2, false)).unwrap();
        assert_eq!(follow.baseline[0].completed_turn, 1);

        let mut next = Box::pin(follow.follower.read());
        let observed = poll_fn(|cx| Poll::Ready(next.as_mut().poll(cx))).await;
        let Poll::Ready(Ok(Some(SessionReadFrame::Changed { state }))) = observed else {
            panic!("the turn completed after the baseline was missed: {observed:?}");
        };
        assert_eq!(state.completed_turn, 2);
    }
}
