//! Read what a caller needs of a Session without first copying its whole log. An open chat's log is read in place
//! or in pieces; a chat that is not open is loaded as before, so a missing or damaged one answers as before.

use std::sync::Arc;

use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_api_session_controller::units::u003::wire::SessionProjectionBaseline;
use dsh_core::events::EventEnvelope;
use dsh_core::ids::SessionId as CoreSessionId;
use dsh_core::session_header::{SessionHeader as CoreSessionHeader, find_inherited_event_count};
use dsh_core_session::units::u023a::LiveSession;
use dsh_prelude::serde_json::{self, Value};
use dsh_session_session_persistence::off_worker;
use dsh_session_session_projection::integration::projection_event;
use dsh_session_session_projection::units::u038a::ProjectionEvent;

use super::{BackendProjectionSession, BrowserBackend};

/// How many events of an open chat are copied at a time.
const PIECE: usize = 1024;

/// A validated complete log starts at zero and has no gaps.
pub(super) fn event_at_seq(events: &[EventEnvelope], seq: u64) -> Option<&EventEnvelope> {
    events.get(usize::try_from(seq).ok()?)
}

#[derive(Clone, Copy)]
pub(super) enum StoredRead {
    Complete,
    HeaderOnly,
}

pub(super) fn session_pieces(
    session: LiveSession,
    start: usize,
    end: usize,
) -> impl Iterator<Item = Vec<EventEnvelope>> + use<> {
    (start..end)
        .step_by(PIECE)
        .map(move |start| session.events_from(start, PIECE.min(end - start)))
}

/// A frozen prefix for projection catch-up. A live log can grow, but committed entries do not change.
pub(super) enum ProjectionHistory {
    Stored(Arc<Vec<EventEnvelope>>),
    Open { session: LiveSession, end: usize },
}

impl ProjectionHistory {
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Stored(events) => events.len(),
            Self::Open { end, .. } => *end,
        }
    }

    pub(super) fn events_in(&self, start: usize, end: usize) -> Vec<ProjectionEvent> {
        let end = end.min(self.len());
        let project = |events: &[EventEnvelope]| {
            events
                .get(start..end)
                .unwrap_or_default()
                .iter()
                .map(projection_event)
                .collect()
        };
        match self {
            Self::Stored(events) => project(events),
            Self::Open { session, .. } => session.read_events(project),
        }
    }
}

impl BrowserBackend {
    /// Extract an owned result. For a live log, `read` must not block or reenter the Session.
    pub(crate) async fn with_session<R>(
        &self,
        session_id: &str,
        read: impl FnOnce(&CoreSessionHeader, &[EventEnvelope]) -> R + Send,
    ) -> Result<R, RemoteFailure> {
        if let Some(session) = self
            .runtime
            .materialized_session(&CoreSessionId::from(session_id))
        {
            let header = session.header();
            return Ok(session.read_events(|events| read(&header, events)));
        }
        let (header, events) = Self::read_stored(
            &self.runtime,
            self.harness_sessions.as_ref(),
            session_id,
            StoredRead::Complete,
        )
        .await?;
        Ok(read(&header, &events))
    }

    pub(crate) async fn session_header(
        &self,
        session_id: &str,
    ) -> Result<CoreSessionHeader, RemoteFailure> {
        if let Some(session) = self
            .runtime
            .materialized_session(&CoreSessionId::from(session_id))
        {
            return Ok(session.header());
        }
        self.stored_header(session_id).await
    }

    async fn stored_header(&self, session_id: &str) -> Result<CoreSessionHeader, RemoteFailure> {
        let (header, _) = Self::read_stored(
            &self.runtime,
            self.harness_sessions.as_ref(),
            session_id,
            StoredRead::HeaderOnly,
        )
        .await?;
        Ok(header)
    }

    /// Match a full read's missing and damaged-log errors without copying an open log.
    pub(super) async fn require_session(&self, session_id: &str) -> Result<(), RemoteFailure> {
        if self
            .runtime
            .materialized_session(&CoreSessionId::from(session_id))
            .is_some()
        {
            return Ok(());
        }
        self.stored_header(session_id).await.map(drop)
    }

    /// The events an open chat has now, in copies of [`PIECE`]; `None` for a chat that is not open.
    pub(super) fn open_pieces(
        &self,
        session_id: &str,
    ) -> Option<impl Iterator<Item = Vec<EventEnvelope>> + use<>> {
        let session = self
            .runtime
            .materialized_session(&CoreSessionId::from(session_id))?;
        let end = session.len();
        Some(session_pieces(session, 0, end))
    }

    /// Fold a fixed prefix of a live log without doing the work under its lock.
    pub(super) async fn fold_session<T: Send>(
        &self,
        session_id: &str,
        mut result: T,
        mut add: impl FnMut(&mut T, &[EventEnvelope]) + Send,
    ) -> Result<T, RemoteFailure> {
        if let Some(pieces) = self.open_pieces(session_id) {
            off_worker(|| pieces.for_each(|piece| add(&mut result, &piece)));
        } else {
            let (_, events) = Self::read_stored(
                &self.runtime,
                self.harness_sessions.as_ref(),
                session_id,
                StoredRead::Complete,
            )
            .await?;
            return Ok(off_worker(move || {
                add(&mut result, &events);
                result
            }));
        }
        Ok(result)
    }

    pub(super) fn open_projection_facade(
        &self,
        session: LiveSession,
        header: &CoreSessionHeader,
    ) -> BackendProjectionSession {
        let (end, inherited) =
            session.read_events(|events| (events.len(), find_inherited_event_count(events).get()));
        BackendProjectionSession {
            token: self.projection_token(header.id.as_str()),
            header_json: serde_json::to_value(header).unwrap_or(Value::Null),
            inherited,
            events: ProjectionHistory::Open { session, end },
        }
    }

    /// Prefer the retained facade so observers and readers share one projection watermark.
    pub(super) fn open_baseline(&self, session: &LiveSession) -> SessionProjectionBaseline {
        if let Some(facade) = self.projections.facade_of(&session.id()) {
            return self.projection_baseline(facade.as_ref());
        }
        self.projection_baseline(&self.open_projection_facade(session.clone(), &session.header()))
    }
}

/// The provider of the model a chat's log names, if it names one.
#[cfg(unix)]
pub(super) fn recorded_provider(events: &[EventEnvelope]) -> Option<String> {
    let mut model = dsh_core_agent::units::u031b::ModelSelectionProjectionState::default();
    events.iter().for_each(|event| model.apply(event));
    model.recorded().map(|recorded| recorded.provider.clone())
}

#[cfg(test)]
#[path = "slim_read_tests.rs"]
mod tests;
